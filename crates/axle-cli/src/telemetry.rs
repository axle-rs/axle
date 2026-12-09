use std::env;
use std::time::SystemTime;

use axle_engine::caching::Planned;
use axle_engine::telemetry::{Attribute, Exporter, Span};
use axle_run::{Notice, Status};
use axle_task_graph::Plan;

use crate::report::Ran;

fn count(ran: &Ran, status: Status) -> u64 {
    let found = ran
        .finished
        .iter()
        .filter(|finished| finished.is_some_and(|(found, _)| found == status))
        .count();
    u64::try_from(found).unwrap_or(u64::MAX)
}

pub(crate) fn send(
    plan: &Plan,
    planned: &[Planned],
    ran: &Ran,
    title: &str,
    failed: bool,
) -> Option<Notice> {
    let exporter = match Exporter::from_env(|name| env::var(name).ok()) {
        Ok(Some(exporter)) => exporter,
        Ok(None) => return None,
        Err(notice) => return Some(notice),
    };
    let tasks: Vec<Span> = plan
        .tasks
        .iter()
        .zip(planned)
        .enumerate()
        .filter_map(|(place, (task, planned))| {
            let (status, _) = ran.finished[place]?;
            let (start, end) = ran.spans[place]?;
            let mut attributes = vec![
                ("axle.task", Attribute::Text(task.id.to_string())),
                ("axle.package", Attribute::Text(task.id.package.clone())),
                ("axle.script", Attribute::Text(task.id.script.clone())),
                ("axle.folder", Attribute::Text(task.folder.to_string())),
                ("axle.status", Attribute::Text(status.as_str().to_owned())),
                ("axle.cache.hit", Attribute::Flag(status == Status::Cached)),
            ];
            if let Some(hash) = planned.hash() {
                attributes.push(("axle.hash", Attribute::Text(hash.to_string())));
            }
            if let Some(saved) = ran.saved[place] {
                let saved = u64::try_from(saved.as_millis()).unwrap_or(u64::MAX);
                attributes.push(("axle.cache.saved_ms", Attribute::Number(saved)));
            }
            Some(Span {
                name: task.id.to_string(),
                start: ran.began + start,
                end: ran.began + end,
                failed: status == Status::Failed,
                attributes,
            })
        })
        .collect();
    let run = Span {
        name: title.to_owned(),
        start: ran.began,
        end: SystemTime::now(),
        failed,
        attributes: vec![
            (
                "axle.version",
                Attribute::Text(env!("CARGO_PKG_VERSION").to_owned()),
            ),
            (
                "axle.tasks",
                Attribute::Number(u64::try_from(plan.tasks.len()).unwrap_or(u64::MAX)),
            ),
            (
                "axle.tasks.passed",
                Attribute::Number(count(ran, Status::Passed)),
            ),
            (
                "axle.tasks.cached",
                Attribute::Number(count(ran, Status::Cached)),
            ),
            (
                "axle.tasks.failed",
                Attribute::Number(count(ran, Status::Failed)),
            ),
        ],
    };
    let body = exporter.body(&run, &tasks, &mut |bytes: &mut [u8]| {
        let _ = getrandom::fill(bytes);
    });
    exporter.send(&body).err()
}
