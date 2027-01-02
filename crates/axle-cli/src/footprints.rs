use std::collections::BTreeMap;

use axle_cache::Http;
use axle_engine::caching::RemoteSettings;
use axle_engine::footprints::Footprints;
use axle_engine::remote::{self, Kind};
use axle_hash::Footprint;
use axle_repository::Workspace;
use axle_run::Notice;
use axle_task_graph::Plan;
use serde_json::json;

use crate::{origin, settings};

fn server(found: &RemoteSettings) -> Http {
    Http::new(
        &found.url.value,
        &found.team,
        found.token.clone(),
        found.timeout,
    )
}

fn repository(workspace: &Workspace) -> serde_json::Value {
    origin::find(&workspace.root, settings::variable, true)["repository"].take()
}

pub(crate) fn wanted(
    workspace: &Workspace,
    plan: &Plan,
    found: Option<&RemoteSettings>,
) -> Option<BTreeMap<String, Footprint>> {
    let found = found.filter(|found| {
        cfg!(target_os = "linux")
            && settings::in_ci()
            && found.mode.read
            && remote::kind(&found.url.value) == Kind::Server
    })?;
    let tasks: Vec<String> = plan.tasks.iter().map(|task| task.id.to_string()).collect();
    let body = json!({ "repository": repository(workspace), "tasks": tasks });
    let mut answer = server(found).send_json("footprints/wanted", &body).ok()?;
    (answer.status == 200)
        .then(|| serde_json::from_value(answer.body["footprints"].take()).ok())
        .flatten()
}

pub(crate) fn send(
    workspace: &Workspace,
    footprints: &Footprints,
    found: &RemoteSettings,
) -> Option<Notice> {
    let recorded = footprints.recorded();
    if recorded.is_empty() || !found.mode.write {
        return None;
    }
    let body = json!({ "repository": repository(workspace), "footprints": recorded });
    let reason = match server(found).send_json("footprints", &body) {
        Ok(answer) if answer.status < 300 => return None,
        Ok(answer) => answer.error().map_or_else(
            || format!("the server answered {}", answer.status),
            str::to_owned,
        ),
        Err(failure) => failure.to_string(),
    };
    Some(Notice::new(
        "footprints-not-sent",
        &format!(
            "Axle couldn't send this run's footprints to {}: {reason}",
            remote::key(&found.url.value)
        ),
        "Check url under [cache.remote] and that the token may write. The tasks' results aren't affected; the footprints are recorded again on the next run.",
    ))
}
