use std::fmt::Write;
use std::fs;
use std::process::ExitCode;

use axle_config::{Source, Sourced, Task};
use axle_engine::Failed;
use axle_repository::{Package, PackageKind, Workspace};
use axle_task_graph::TaskKind;
use axle_ui::{BOLD, DIM};
use serde_json::{Map, Value, json};

use crate::output::{self, counted, joined_or};
use crate::repository::{self, Plugins};

struct Row {
    key: &'static str,
    value: String,
    from: String,
}

pub(crate) fn run(name: &str, json: bool) -> ExitCode {
    output::finish(shown(name, json), json)
}

fn shown(name: &str, json: bool) -> Result<String, Failed> {
    let (workspace, config) = repository::configured(Plugins::Optional)?;
    let place = axle_task_graph::package(&workspace, name).map_err(Failed::from)?;
    let package = &workspace.packages[place];
    let scripts = scripts(&workspace, package);
    let tasks: Vec<(&str, Task)> = package
        .scripts
        .iter()
        .map(|script| {
            (
                script.as_str(),
                config.task(package.path.as_str(), script, None),
            )
        })
        .collect();
    if json {
        return Ok(format!(
            "{:#}",
            report(&workspace, package, &scripts, &tasks)
        ));
    }
    let kind = match (package.kind, &package.plugin) {
        (PackageKind::Plugin, Some(plugin)) => format!("a project from the plugin {plugin}"),
        (PackageKind::Project | PackageKind::Plugin, _) => "a project".to_owned(),
        (PackageKind::Package, _) => {
            let manager = workspace.package_manager.to_string();
            let article = if manager == "npm" || manager.starts_with('a') {
                "an"
            } else {
                "a"
            };
            format!("{article} {manager} package")
        }
    };
    let mut text = format!("{BOLD}{}{BOLD:#} ({}), {kind}", package.name, package.path);
    if let [tag] = package.tags.as_slice() {
        let _ = write!(text, ", tag {tag}");
    } else if let [first @ .., last] = package.tags.as_slice() {
        let _ = write!(text, ", tags {} and {last}", first.join(", "));
    }
    for (script, task) in &tasks {
        let rows = rows(script, task, &scripts);
        let width = rows
            .iter()
            .map(|row| row.value.chars().count())
            .max()
            .unwrap_or(0);
        let _ = write!(text, "\n\n{BOLD}{script}{BOLD:#}");
        for row in rows {
            let _ = write!(
                text,
                "\n  {:<14} {:<width$}  {DIM}{}{DIM:#}",
                row.key, row.value, row.from
            );
        }
    }
    if tasks.is_empty() {
        text.push_str("\n\nIt has no tasks.");
    }
    Ok(text)
}

fn scripts(workspace: &Workspace, package: &Package) -> Map<String, Value> {
    let file = workspace
        .root
        .join(package.path.as_str())
        .join("package.json");
    fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|manifest| manifest.get("scripts")?.as_object().cloned())
        .unwrap_or_default()
}

fn from<T>(found: &Sourced<T>) -> String {
    let mut text = found.from.to_string();
    for weaker in &found.adds_to {
        let _ = write!(text, ", adds to {weaker}");
    }
    text
}

fn command(script: &str, task: &Task, scripts: &Map<String, Value>) -> Row {
    let (value, from) = match &task.command {
        Some(found) => (found.value.clone(), from(found)),
        None => (
            scripts
                .get(script)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            Source::Script.to_string(),
        ),
    };
    Row {
        key: "command",
        value,
        from,
    }
}

fn row(key: &'static str, value: String, from: String) -> Row {
    Row { key, value, from }
}

fn listed(key: &'static str, found: Option<&Sourced<Vec<String>>>) -> Option<Row> {
    found.map(|found| row(key, joined_or(&found.value, "nothing"), from(found)))
}

fn flag(key: &'static str, found: Option<&Sourced<bool>>) -> Option<Row> {
    found.map(|found| row(key, found.value.to_string(), from(found)))
}

fn by_default(key: &'static str, value: String) -> Row {
    row(key, value, Source::Default.to_string())
}

fn rows(script: &str, task: &Task, scripts: &Map<String, Value>) -> Vec<Row> {
    let kind = axle_task_graph::kind(script, task);
    let mut rows: Vec<Row> = task
        .description
        .iter()
        .map(|found| row("description", found.value.clone(), from(found)))
        .collect();
    rows.push(command(script, task, scripts));
    rows.extend(listed("arguments", task.arguments.as_ref()));
    let inputs = task.inputs.as_ref().map(|found| Sourced {
        value: found.value.iter().map(ToString::to_string).collect(),
        from: found.from.clone(),
        adds_to: found.adds_to.clone(),
    });
    rows.extend(listed(
        "fallbackArguments",
        task.fallback_arguments.as_ref(),
    ));
    rows.extend(listed("inputs", inputs.as_ref()));
    rows.extend(listed("testFiles", task.test_files.as_ref()));
    rows.push(
        listed("dependsOn", task.depends_on.as_ref()).unwrap_or_else(|| {
            let value = if kind == TaskKind::Script {
                format!("^{script}")
            } else {
                "nothing".to_owned()
            };
            by_default("dependsOn", value)
        }),
    );
    rows.push(
        listed("outputs", task.outputs.as_ref())
            .unwrap_or_else(|| by_default("outputs", "found after the run".to_owned())),
    );
    rows.extend(listed("env", task.env.as_ref()));
    rows.extend(listed("passThroughEnv", task.pass_through_env.as_ref()));
    for (name, value) in &task.set_env {
        rows.push(row(
            "setEnv",
            format!("{name}={}", value.value),
            from(value),
        ));
    }
    rows.extend(running(task, kind));
    rows
}

fn running(task: &Task, kind: TaskKind) -> Vec<Row> {
    let persistent = flag("persistent", task.persistent.as_ref())
        .unwrap_or_else(|| by_default("persistent", (kind == TaskKind::LongRunning).to_string()));
    let cache = if persistent.value == "true" {
        row(
            "cache",
            "never, as a persistent task".to_owned(),
            persistent.from.clone(),
        )
    } else {
        flag("cache", task.cache.as_ref())
            .unwrap_or_else(|| by_default("cache", task.cache().to_string()))
    };
    let mut rows = vec![cache, persistent];
    rows.extend(listed("with", task.with.as_ref()));
    if let Some(ready) = &task.ready {
        rows.push(row(
            "ready",
            ready.check.value.to_string(),
            from(&ready.check),
        ));
        rows.push(row(
            "ready timeout",
            counted(
                usize::try_from(ready.timeout.value).unwrap_or(usize::MAX),
                "second",
            ),
            from(&ready.timeout),
        ));
    }
    rows.extend(flag("exclusive", task.exclusive.as_ref()));
    rows.extend(flag("interactive", task.interactive.as_ref()));
    rows.extend(flag("batch", task.batch.as_ref()));
    rows.extend(flag("restart", task.restart.as_ref()));
    rows.extend(flag("split", task.split.as_ref()));
    if let Some(retries) = &task.retries {
        rows.push(row("retries", retries.value.to_string(), from(retries)));
    }
    if let Some(timeout) = &task.timeout {
        rows.push(row("timeout", timeout.value.to_string(), from(timeout)));
    }
    if let Some(first) = task.variants.values().next() {
        let names: Vec<String> = task.variants.keys().cloned().collect();
        rows.push(row("variants", names.join(", "), first.to_string()));
    }
    rows
}

fn report(
    workspace: &Workspace,
    package: &Package,
    scripts: &Map<String, Value>,
    tasks: &[(&str, Task)],
) -> Value {
    let tasks: Map<String, Value> = tasks
        .iter()
        .map(|(script, task)| {
            let mut value = serde_json::to_value(task).unwrap_or_default();
            if let (Value::Object(fields), None) = (&mut value, &task.command) {
                fields.insert(
                    "script".to_owned(),
                    scripts.get(*script).cloned().unwrap_or(Value::Null),
                );
            }
            ((*script).to_owned(), value)
        })
        .collect();
    json!({
        "formatVersion": crate::FORMAT_VERSION,
        "name": package.name,
        "folder": package.path,
        "kind": package.kind,
        "packageManager": workspace.package_manager,
        "tags": package.tags,
        "tasks": tasks,
    })
}
