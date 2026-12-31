use std::fs;
use std::io::Write as _;
use std::time::{Duration, SystemTime};

use axle_cache::{Http, Received};
use axle_engine::Failed;
use axle_engine::caching::{Planned, RemoteSettings};
use axle_repository::Workspace;
use axle_run::{Event, Notice, Status};
use axle_task_graph::Plan;
use serde_json::{Value, json};

use crate::page::{FOLDER, Page};
use crate::{origin, settings};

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
    outputs: Option<Vec<Kept>>,
}

const STEP_SUMMARY: &str = "GITHUB_STEP_SUMMARY";
const KEPT: usize = 32 * 1024;
const SENT: usize = 1024 * 1024;

#[derive(Clone, Default)]
struct Kept {
    bytes: Vec<u8>,
    cut: bool,
}

impl Kept {
    fn add(&mut self, line: &[u8]) {
        self.bytes.extend_from_slice(line);
        self.bytes.push(b'\n');
        if self.bytes.len() > KEPT {
            let over = self.bytes.len() - KEPT;
            let from = self.bytes[over..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(over, |end| over + end + 1);
            self.bytes.drain(..from);
            self.cut = true;
        }
    }
}

impl Ran {
    pub(crate) fn new(tasks: usize, logs: bool) -> Self {
        Self {
            outputs: logs.then(|| vec![Kept::default(); tasks]),
            began: SystemTime::now(),
            finished: vec![None; tasks],
            saved: vec![None; tasks],
            spans: vec![None; tasks],
        }
    }

    fn outputs(&self) -> Vec<Option<(String, bool)>> {
        let Some(outputs) = &self.outputs else {
            return vec![None; self.finished.len()];
        };
        let failed = |place: &usize| matches!(self.finished[*place], Some((Status::Failed, _)));
        let mut order: Vec<usize> = (0..outputs.len()).collect();
        order.sort_by_key(|place| !failed(place));
        let mut left = SENT;
        let mut sent = vec![None; outputs.len()];
        for place in order {
            let kept = &outputs[place];
            if !kept.bytes.is_empty() && kept.bytes.len() <= left {
                left -= kept.bytes.len();
                sent[place] = Some((String::from_utf8_lossy(&kept.bytes).into_owned(), kept.cut));
            }
        }
        sent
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
            Event::Output { place, line, .. } => {
                if let Some(kept) = self.outputs.as_mut().and_then(|all| all.get_mut(*place)) {
                    kept.add(line);
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn milliseconds(time: SystemTime) -> u128 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

pub(crate) fn built(plan: &Plan, planned: &[Planned], ran: &Ran, title: &str) -> Value {
    let outputs = ran.outputs();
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
            let mut task = json!({
                "task": task.id.to_string(),
                "folder": task.folder,
                "hash": planned.hash(),
                "status": finished.map(|(status, _)| status),
                "durationMs": finished.map(|(_, duration)| duration.as_millis()),
                "savedMs": ran.saved[place].map(|saved| saved.as_millis()),
                "startMs": span.map(|(start, _)| start.as_millis()),
                "endMs": span.map(|(_, end)| end.as_millis()),
                "inputs": inputs,
            });
            if let Some((output, cut)) = &outputs[place] {
                task["output"] = json!(output);
                task["outputCut"] = json!(cut);
            }
            task
        })
        .collect();
    json!({
        "formatVersion": crate::FORMAT_VERSION,
        "version": env!("CARGO_PKG_VERSION"),
        "title": title,
        "startedAt": milliseconds(ran.began),
        "finishedAt": milliseconds(SystemTime::now()),
        "tasks": tasks,
    })
}

pub(crate) fn send(
    workspace: &Workspace,
    report: &Value,
    remote: &RemoteSettings,
    build: Option<i64>,
) -> Result<Received, Notice> {
    let mut body = origin::find(&workspace.root, settings::variable, settings::in_ci());
    body["build"] = json!(build);
    body["report"] = report.clone();
    let server = Http::new(
        &remote.url.value,
        &remote.team,
        remote.token.clone(),
        remote.timeout,
    );
    server.report(&body).map_err(|failure| {
        Notice::new(
            "run-report-not-sent",
            &format!(
                "Axle couldn't send the run's report to {}: {failure}",
                axle_engine::remote::key(&remote.url.value)
            ),
            "Check url under [cache.remote], the token from axle login or AXLE_REMOTE_CACHE_TOKEN, and that the server keeps run reports. The tasks' results aren't affected.",
        )
    })
}

pub(crate) fn received(received: &Received, json: bool) {
    if let (Some(url), false) = (&received.url, json) {
        axle_ui::ask::note(&format!("Run report: {url}"));
    }
    let (Some(summary), Some(file)) = (&received.summary, settings::variable(STEP_SUMMARY)) else {
        return;
    };
    if let Ok(mut file) = fs::OpenOptions::new().append(true).create(true).open(file) {
        let _ = writeln!(file, "{summary}");
    }
}

pub(crate) fn write(workspace: &Workspace, report: &Value) -> Result<String, Failed> {
    let folder = workspace.root.join(FOLDER);
    let runs = folder.join("runs");
    let name = format!("{FOLDER}/runs/{}", report["finishedAt"]);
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
        PAGE.with(report),
    )
    .map_err(failed)?;
    Ok(name)
}
