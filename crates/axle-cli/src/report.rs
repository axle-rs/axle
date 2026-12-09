use std::fs;
use std::time::{Duration, SystemTime};

use axle_engine::Failed;
use axle_engine::caching::Planned;
use axle_repository::Workspace;
use axle_run::{Event, Status};
use axle_task_graph::Plan;
use serde_json::{Value, json};

use crate::page::Page;

const FOLDER: &str = ".axle";
const PAGE: Page = Page {
    html: include_str!("../../../inspector/src/page.html"),
    style: include_str!("../../../inspector/src/style.css"),
    logic: include_str!(concat!(env!("OUT_DIR"), "/inspector.js")),
    app: include_str!(concat!(env!("OUT_DIR"), "/inspector-app.js")),
};

pub(crate) struct Ran {
    pub(crate) began: SystemTime,
    pub(crate) finished: Vec<Option<(Status, Duration)>>,
    pub(crate) saved: Vec<Option<Duration>>,
    pub(crate) spans: Vec<Option<(Duration, Duration)>>,
}

impl Ran {
    pub(crate) fn new(tasks: usize) -> Self {
        Self {
            began: SystemTime::now(),
            finished: vec![None; tasks],
            saved: vec![None; tasks],
            spans: vec![None; tasks],
        }
    }

    pub(crate) fn record(&mut self, event: &Event) {
        match event {
            Event::TaskFinished {
                place,
                at,
                status,
                duration,
                ..
            } => {
                self.finished[*place] = Some((*status, *duration));
                self.spans[*place] = Some((at.saturating_sub(*duration), *at));
            }
            Event::CacheHit { place, saved, .. } => self.saved[*place] = Some(*saved),
            _ => {}
        }
    }
}

pub(crate) fn milliseconds(time: SystemTime) -> u128 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

pub(crate) fn write(
    workspace: &Workspace,
    plan: &Plan,
    planned: &[Planned],
    ran: &Ran,
    title: &str,
) -> Result<String, Failed> {
    let tasks: Vec<Value> = plan
        .tasks
        .iter()
        .zip(planned)
        .enumerate()
        .map(|(place, (task, planned))| {
            let inputs = planned.inputs().map(|inputs| {
                json!({
                    "command": inputs.command,
                    "variant": inputs.variant,
                    "files": inputs.files,
                    "uses": inputs.uses,
                    "env": inputs.env.keys().collect::<Vec<_>>(),
                    "commands": inputs.commands.keys().collect::<Vec<_>>(),
                    "dependencies": inputs.dependencies,
                    "arguments": inputs.arguments,
                    "runtime": inputs.runtime,
                })
            });
            let finished = ran.finished[place];
            let span = ran.spans[place];
            json!({
                "task": task.id.to_string(),
                "folder": task.folder,
                "hash": planned.hash(),
                "status": finished.map(|(status, _)| status),
                "durationMs": finished.map(|(_, duration)| duration.as_millis()),
                "savedMs": ran.saved[place].map(|saved| saved.as_millis()),
                "startMs": span.map(|(start, _)| start.as_millis()),
                "endMs": span.map(|(_, end)| end.as_millis()),
                "inputs": inputs,
            })
        })
        .collect();
    let now = SystemTime::now();
    let report = json!({
        "formatVersion": crate::FORMAT_VERSION,
        "version": env!("CARGO_PKG_VERSION"),
        "title": title,
        "startedAt": milliseconds(ran.began),
        "finishedAt": milliseconds(now),
        "tasks": tasks,
    });
    let folder = workspace.root.join(FOLDER);
    let runs = folder.join("runs");
    let name = format!("{FOLDER}/runs/{}", milliseconds(now));
    let failed = |error: std::io::Error| {
        Failed::new(
            "report-not-written",
            &format!("Axle couldn't write the run report {name}.json: {error}"),
            "Check that the repository's folder can be written.",
        )
    };
    fs::create_dir_all(&runs).map_err(failed)?;
    axle_engine::caching::ignored(&folder);
    fs::write(
        workspace.root.join(format!("{name}.json")),
        format!("{report:#}\n"),
    )
    .map_err(failed)?;
    fs::write(
        workspace.root.join(format!("{name}.html")),
        PAGE.with(&report),
    )
    .map_err(failed)?;
    Ok(name)
}
