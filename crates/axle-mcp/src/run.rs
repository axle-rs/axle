use std::collections::{HashMap, VecDeque};
use std::fmt::Write;

use serde_json::{Value, json};

use crate::Axle;
use crate::tools::refused;

const KEPT_LINES: usize = 200;

#[derive(Default)]
struct Events {
    output: HashMap<String, VecDeque<String>>,
    finished: Vec<Value>,
    warnings: Vec<Value>,
    summary: Option<Value>,
    error: Option<Value>,
}

impl Events {
    fn read(&mut self, line: &str) -> bool {
        let Ok(event @ Value::Object(_)) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        if !event["event"].is_string() {
            return false;
        }
        let task = event["task"].as_str().unwrap_or_default().to_owned();
        match event["event"].as_str() {
            Some("output") => {
                let kept = self.output.entry(task).or_default();
                if kept.len() == KEPT_LINES {
                    kept.pop_front();
                }
                kept.push_back(event["line"].as_str().unwrap_or_default().to_owned());
            }
            Some("task-finished") => self.finished.push(event),
            Some("task-skipped") => self.finished.push(json!({
                "task": task,
                "status": "skipped",
                "reason": event["reason"],
            })),
            Some("warning") => self.warnings.push(json!({
                "task": event.get("task"),
                "code": event["code"],
                "message": event["message"],
            })),
            Some("run-finished") => self.summary = Some(event),
            Some("error") => self.error = Some(event),
            _ => {}
        }
        true
    }
}

pub(crate) fn tasks(axle: &mut impl Axle, command: &[String]) -> Value {
    let mut checked = Events::default();
    let mut planned = Vec::new();
    let mut dry = command.to_vec();
    dry.push("--dry=json".to_owned());
    let finished = match axle.run(&dry, &mut |line| {
        if !checked.read(line) {
            planned.push(line.to_owned());
        }
    }) {
        Ok(finished) => finished,
        Err(error) => return refused(&format!("Axle couldn't start: {error}")),
    };
    if let Some(error) = &checked.error {
        return refused(&explained(error));
    }
    if !finished.success {
        return refused(
            format!("Axle couldn't plan the run. {}", finished.stderr.trim()).trim_end(),
        );
    }
    let Some(planned) = serde_json::from_str::<Value>(&planned.join("\n"))
        .ok()
        .and_then(|planned| planned.get("tasks").and_then(Value::as_array).cloned())
    else {
        return refused("Axle couldn't read the plan of the run");
    };
    let persistent: Vec<&str> = planned
        .iter()
        .filter(|task| task["persistent"] == true)
        .filter_map(|task| task["task"].as_str())
        .collect();
    if !persistent.is_empty() {
        return refused(&format!(
            "run_tasks doesn't run persistent tasks, since they never finish: {}. Start them in a terminal instead.",
            persistent.join(", ")
        ));
    }
    let mut events = Events::default();
    let mut running = command.to_vec();
    running.extend(["--json".to_owned(), "--ui=stream".to_owned()]);
    let finished = match axle.run(&running, &mut |line| {
        events.read(line);
    }) {
        Ok(finished) => finished,
        Err(error) => return refused(&format!("Axle couldn't start: {error}")),
    };
    if let Some(error) = &events.error {
        return refused(&explained(error));
    }
    let Some(summary) = events.summary.take() else {
        return refused(
            format!(
                "The run ended before it finished. {}",
                finished.stderr.trim()
            )
            .trim_end(),
        );
    };
    report(events, &summary)
}

fn explained(error: &Value) -> String {
    let message = error["message"]
        .as_str()
        .unwrap_or("Axle couldn't plan the run");
    match error["hint"].as_str() {
        Some(hint) if !hint.is_empty() => format!("{message}\n{hint}"),
        _ => message.to_owned(),
    }
}

fn report(mut events: Events, summary: &Value) -> Value {
    let count = |field: &str| summary[field].as_u64().unwrap_or_default();
    let mut text = format!(
        "{} passed, {} of them from the cache; {} failed; {} skipped.",
        count("passed"),
        count("cached"),
        count("failed"),
        count("skipped"),
    );
    let tasks: Vec<Value> = events
        .finished
        .iter()
        .map(|finished| {
            let task = finished["task"].as_str().unwrap_or_default();
            if finished["status"] == "skipped" {
                return finished.clone();
            }
            let mut shown = json!({
                "task": task,
                "status": finished["status"],
                "exitCode": finished["exitCode"],
                "durationMs": finished["durationMs"],
            });
            if finished["status"] == "failed" {
                let output: Vec<String> = events.output.remove(task).unwrap_or_default().into();
                let _ = write!(
                    text,
                    "\n\n{task} failed with exit code {}:\n{}",
                    finished["exitCode"],
                    output.join("\n")
                );
                shown["output"] = json!(output);
            }
            shown
        })
        .collect();
    let failed = count("failed") > 0;
    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": {
            "passed": count("passed"),
            "cached": count("cached"),
            "failed": count("failed"),
            "skipped": count("skipped"),
            "durationMs": summary["durationMs"],
            "tasks": tasks,
            "warnings": events.warnings,
        },
        "isError": failed,
    })
}
