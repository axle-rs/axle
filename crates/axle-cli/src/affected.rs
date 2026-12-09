use std::process::ExitCode;
use std::sync::Arc;

use axle_engine::Failed;
use axle_engine::compare::{self, Found};
use axle_engine::impact;
use axle_repository::Workspace;
use axle_task_graph::{All, Cause, Explained, Reason, Request, Selection};
use axle_ui::{BOLD, DIM};
use serde_json::{Value, json};

use crate::arguments::Compare;
use crate::output::{self, counted};
use crate::repository::{self, Plugins};

const SHOWN_FILES: usize = 10;

pub(crate) fn run(json: bool, exit_code: Option<&[String]>, options: &Compare) -> ExitCode {
    let mut reached = false;
    let shown = repository::configured(Plugins::Required).and_then(|(workspace, config)| {
        let found = compare::find(&workspace, &config, &options.into())?;
        if let Some(names) = exit_code {
            let watched = names
                .iter()
                .map(|name| axle_task_graph::package(&workspace, name))
                .collect::<Result<Vec<usize>, _>>()
                .map_err(Failed::from)?;
            reached = affected(&found)
                .any(|(position, _)| watched.is_empty() || watched.contains(&position));
        }
        if json {
            return Ok(report(&workspace, &found));
        }
        warn(&found.warnings);
        Ok(listing(&workspace, &found))
    });
    let failed = shown.is_err();
    let code = output::finish(shown, json);
    if exit_code.is_some() && !failed {
        return if reached {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        };
    }
    code
}

pub(crate) fn files(json: bool, task: &str, options: &Compare) -> ExitCode {
    let shown = repository::configured(Plugins::Required).and_then(|(workspace, config)| {
        let found = compare::find(&workspace, &config, &options.into())?;
        let request = compare::narrowed(
            Request {
                tasks: vec![task.to_owned()],
                impact: Some(Arc::new(impact::impact(&workspace, found.changed.clone()))),
                ..Request::default()
            },
            &found,
        );
        let plan =
            axle_task_graph::plan_tests(&workspace, &config, &request).map_err(Failed::from)?;
        let selected: Vec<(&axle_task_graph::Task, &Selection)> = plan
            .tasks
            .iter()
            .filter(|task| task.requested)
            .filter_map(|task| Some((task, task.selection.as_ref()?)))
            .collect();
        if json {
            let tasks: Vec<Value> = selected
                .iter()
                .map(|(task, selection)| {
                    let mut entry = json!({
                        "task": task.id.to_string(),
                        "package": task.id.package,
                        "folder": task.folder,
                    });
                    if let (Value::Object(entry), Value::Object(selection)) =
                        (&mut entry, selection_json(selection))
                    {
                        entry.extend(selection);
                    }
                    entry
                })
                .collect();
            let warnings: Vec<String> = found.warnings.iter().map(ToString::to_string).collect();
            let report = json!({
                "formatVersion": crate::FORMAT_VERSION,
                "base": found.changes.base,
                "head": found.changes.head,
                "task": task,
                "tasks": tasks,
                "warnings": warnings,
            });
            return Ok(format!("{report:#}"));
        }
        warn(&found.warnings);
        let mut lines = vec![summary(&found)];
        for (task, selection) in &selected {
            lines.push(String::new());
            lines.push(format!(
                "{BOLD}{}{BOLD:#}  {DIM}{}{DIM:#}",
                task.id,
                described(selection)
            ));
            if let Selection::Files { tests, .. } = selection {
                lines.extend(tests.iter().map(|test| format!("  {}", test.file)));
            }
        }
        Ok(lines.join("\n"))
    });
    output::finish(shown, json)
}

pub(crate) fn described(selection: &Selection) -> String {
    match selection {
        Selection::Files { tests, .. } => {
            format!("{} the change reaches", counted(tests.len(), "test file"))
        }
        Selection::All(all) => format!("every test, since {}", because(all)),
    }
}

fn because(all: &All) -> String {
    match all {
        All::NotCompared => "nothing is compared without --affected".to_owned(),
        All::Root => "it's a task of the repository's root".to_owned(),
        All::Everything => {
            "a file outside every package changed, or Axle couldn't tell what changed".to_owned()
        }
        All::Lockfile => "dependencies it uses changed in the lockfile".to_owned(),
        All::NothingRead => "none of the changed files are among the files it reads".to_owned(),
        All::Untraced(file) => {
            format!(
                "{file} changed, and none of its test files import it, directly or through other files"
            )
        }
        All::Deleted(file) => {
            format!("{file} was deleted, and a test runner can't be given a file that's gone")
        }
        All::TooLong(count) => format!(
            "its {} wouldn't fit on a command line",
            counted(*count, "file")
        ),
    }
}

pub(crate) fn selection_json(selection: &Selection) -> Value {
    match selection {
        Selection::Files { changed, tests, .. } => json!({
            "runs": "some",
            "tests": tests
                .iter()
                .map(|test| json!({ "file": test.file, "reaches": test.reaches }))
                .collect::<Vec<_>>(),
            "changed": changed,
        }),
        Selection::All(all) => {
            let (reason, file) = match all {
                All::NotCompared => ("not-compared", None),
                All::Root => ("root", None),
                All::Everything => ("everything", None),
                All::Lockfile => ("lockfile", None),
                All::NothingRead => ("nothing-read", None),
                All::Untraced(file) => ("untraced", Some(file)),
                All::Deleted(file) => ("deleted", Some(file)),
                All::TooLong(_) => ("too-long", None),
            };
            let mut entry = json!({ "runs": "all", "reason": reason, "message": because(all) });
            if let Some(file) = file {
                entry["file"] = json!(file);
            }
            entry
        }
    }
}

fn explain_file(workspace: &Workspace, found: &Found, file: &str) -> String {
    if found.changed.everything {
        return format!(
            "{file} counts as affected because a file outside every package changed, or Axle couldn't tell what changed."
        );
    }
    match impact::trace(workspace, &found.changed, file) {
        None => format!(
            "{file} isn't affected: neither it nor anything it imports, directly or through other files, changed {}.",
            since(found)
        ),
        Some(chain) if chain.len() == 1 => format!("{file} is affected because it changed."),
        Some(chain) => format!(
            "{file} is affected because {} changed, and it imports it:\n\n  {}",
            chain[chain.len() - 1],
            chain.join(" → ")
        ),
    }
}

pub(crate) fn why(target: &str, options: &Compare) -> ExitCode {
    let explained = repository::configured(Plugins::Required).and_then(|(workspace, config)| {
        if target.contains('#') {
            let found = compare::find(&workspace, &config, &options.into())?;
            warn(&found.warnings);
            let explained = axle_task_graph::why(&workspace, &config, target, &found.changed)
                .map_err(Failed::from)?;
            let projects = config
                .affected
                .as_ref()
                .is_some_and(|affected| affected.value == axle_config::Affected::Projects);
            return explain_task(&workspace, &found, target, explained, projects);
        }
        let position = match axle_task_graph::package(&workspace, target) {
            Ok(position) => position,
            Err(error) => {
                let file = target.replace('\\', "/");
                let file = file.trim_start_matches("./");
                if !workspace.root.join(file).is_file() {
                    return Err(Failed::from(error));
                }
                let found = compare::find(&workspace, &config, &options.into())?;
                warn(&found.warnings);
                return Ok(explain_file(&workspace, &found, file));
            }
        };
        let found = compare::find(&workspace, &config, &options.into())?;
        warn(&found.warnings);
        Ok(explain(&workspace, &found, position))
    });
    output::finish(explained, false)
}

fn since(found: &Found) -> String {
    match &found.changes.head {
        Some(head) => format!("between {} and {head}", found.changes.base),
        None => format!("since {}", found.changes.base),
    }
}

fn explain_task(
    workspace: &Workspace,
    found: &Found,
    task: &str,
    explained: Option<Explained>,
    projects: bool,
) -> Result<String, Failed> {
    let Some(Explained { chain, cause }) = explained else {
        return Ok(format!(
            "{task} isn't affected: nothing it reads changed {}, and no task it waits for is affected.",
            since(found)
        ));
    };
    let origin = &chain[chain.len() - 1];
    let mut lines = Vec::new();
    if chain.len() > 1 {
        let names: Vec<String> = chain.iter().map(ToString::to_string).collect();
        lines.push(format!(
            "{task} is affected because it waits for {origin}, which is affected:"
        ));
        lines.push(String::new());
        lines.push(format!("  {}", names.join(" → ")));
        lines.push(String::new());
    }
    match cause {
        Cause::Input { file, entry } => lines.push(format!(
            "{origin} is affected because {file} changed, and its input \"{entry}\" matches it."
        )),
        Cause::Changed(files) => {
            lines.push(format!("{origin} is affected because these files changed:"));
            lines.push(String::new());
            lines.extend(shown(&files));
        }
        Cause::Lockfile => lines.push(format!(
            "{origin} uses dependencies that changed in {}.",
            found.lockfile.unwrap_or("the lockfile")
        )),
        Cause::Everything(files) if files.is_empty() => lines.push(format!(
            "{origin} counts as affected because Axle couldn't tell what changed, as the warning says."
        )),
        Cause::Everything(files) => {
            lines.push(format!(
                "{origin} is affected because files outside every package changed, and every task reads them:"
            ));
            lines.push(String::new());
            lines.extend(shown(&files));
        }
        Cause::Project(_) => {
            let package = axle_task_graph::package(workspace, &origin.package)
                .map_err(Failed::from)?;
            lines.push(if projects {
                format!(
                    "{origin} is affected whenever {} is, as axle.toml sets affected = \"projects\":",
                    origin.package
                )
            } else {
                format!(
                    "{origin} declares no inputs, so it's affected whenever {} is:",
                    origin.package
                )
            });
            lines.push(String::new());
            lines.push(explain(workspace, found, package));
        }
    }
    Ok(lines.join("\n"))
}

fn name(workspace: &Workspace, position: usize) -> &str {
    &workspace.packages[position].name
}

fn affected(found: &Found) -> impl Iterator<Item = (usize, &Reason)> {
    found
        .reasons
        .iter()
        .enumerate()
        .filter_map(|(position, reason)| Some((position, reason.as_ref()?)))
}

fn listing(workspace: &Workspace, found: &Found) -> String {
    let mut lines = vec![summary(found)];
    let rows: Vec<(&str, String)> = affected(found)
        .map(|(position, reason)| {
            let why = match reason {
                Reason::Changed(_) => "changed".to_owned(),
                Reason::Lockfile => format!(
                    "uses dependencies that changed in {}",
                    found.lockfile.unwrap_or("the lockfile")
                ),
                Reason::Everything(files) if files.is_empty() => {
                    "counts as affected, as the warning says".to_owned()
                }
                Reason::Everything(_) => "a file outside every package changed".to_owned(),
                Reason::Dependent { through } => {
                    format!("depends on {}", name(workspace, *through))
                }
            };
            (name(workspace, position), why)
        })
        .collect();
    if rows.is_empty() {
        return lines.remove(0);
    }
    let width = rows
        .iter()
        .map(|(name, _)| name.chars().count())
        .max()
        .unwrap_or(0);
    lines.push(String::new());
    lines.extend(rows.iter().map(|(name, why)| {
        let padding = " ".repeat(width - name.chars().count());
        format!("{BOLD}{name}{BOLD:#}{padding}  {DIM}{why}{DIM:#}")
    }));
    lines.join("\n")
}

fn report(workspace: &Workspace, found: &Found) -> String {
    let packages: Vec<_> = affected(found)
        .map(|(position, reason)| {
            let package = &workspace.packages[position];
            let mut entry = json!({ "name": package.name, "path": package.path });
            let (kind, through) = match reason {
                Reason::Changed(_) => ("changed", None),
                Reason::Lockfile => ("lockfile", None),
                Reason::Everything(_) => ("everything", None),
                Reason::Dependent { through } => ("dependent", Some(name(workspace, *through))),
            };
            entry["reason"] = json!(kind);
            if let Some(through) = through {
                entry["through"] = json!(through);
            }
            entry
        })
        .collect();
    let warnings: Vec<String> = found.warnings.iter().map(ToString::to_string).collect();
    let report = json!({
        "formatVersion": crate::FORMAT_VERSION,
        "base": found.changes.base,
        "head": found.changes.head,
        "packages": packages,
        "warnings": warnings,
    });
    format!("{report:#}")
}

fn explain(workspace: &Workspace, found: &Found, position: usize) -> String {
    let package = name(workspace, position);
    let Some(reason) = &found.reasons[position] else {
        return format!(
            "{package} isn't affected: nothing in it, or in the packages it depends on, changed {}.",
            since(found)
        );
    };
    let mut chain = vec![position];
    let mut cause = reason;
    while let Reason::Dependent { through } = cause {
        chain.push(*through);
        match &found.reasons[*through] {
            Some(next) => cause = next,
            None => break,
        }
    }
    let origin = chain[chain.len() - 1];
    let origin_name = name(workspace, origin);
    let mut lines = Vec::new();
    if chain.len() > 1 {
        let names: Vec<&str> = chain.iter().map(|&place| name(workspace, place)).collect();
        lines.push(format!(
            "{package} is affected because {origin_name} changed, and {package} depends on it:"
        ));
        lines.push(String::new());
        lines.push(format!("  {}", names.join(" → ")));
        lines.push(String::new());
    }
    match cause {
        Reason::Changed(files) => {
            if chain.len() == 1 {
                lines.push(format!("{package} is affected because files in it changed."));
                lines.push(String::new());
            }
            lines.push(format!("Changed in {origin_name}:"));
            lines.extend(shown(files));
        }
        Reason::Lockfile => lines.push(format!(
            "{} uses dependencies that changed in {}.",
            if chain.len() == 1 { package } else { origin_name },
            found.lockfile.unwrap_or("the lockfile")
        )),
        Reason::Everything(files) if files.is_empty() => lines.push(format!(
            "{package} counts as affected because Axle couldn't tell what changed, as the warning says."
        )),
        Reason::Everything(files) => {
            lines.push(format!(
                "{package} is affected because files outside every package changed, and Axle can't tell which packages use them:"
            ));
            lines.push(String::new());
            lines.extend(shown(files));
        }
        Reason::Dependent { .. } => {}
    }
    lines.join("\n")
}

fn shown(files: &[axle_repository::RelativePath]) -> Vec<String> {
    let mut lines: Vec<String> = files
        .iter()
        .take(SHOWN_FILES)
        .map(|file| format!("  {file}"))
        .collect();
    if files.len() > SHOWN_FILES {
        lines.push(format!("  and {} more", files.len() - SHOWN_FILES));
    }
    lines
}

pub(crate) fn warn(warnings: &[compare::Warning]) {
    for warning in warnings {
        axle_ui::warning(&warning.to_string(), warning.hint());
    }
}

pub(crate) fn summary(found: &Found) -> String {
    let changes = &found.changes;
    let compared = match &changes.head {
        Some(head) => format!("Comparing {} with {head}", changes.base),
        None => format!("Comparing with {}", changes.base),
    };
    let files = counted(changes.files.len(), "file");
    let mut direct = 0;
    let mut dependents = 0;
    let mut everything = false;
    for reason in found.reasons.iter().flatten() {
        match reason {
            Reason::Changed(_) | Reason::Lockfile => direct += 1,
            Reason::Dependent { .. } => dependents += 1,
            Reason::Everything(_) => everything = true,
        }
    }
    let what = if changes.shallow {
        "the history is too short to tell what changed.".to_owned()
    } else if everything {
        format!("{files} changed, so every package is affected.")
    } else if direct == 0 && changes.files.is_empty() {
        "nothing changed.".to_owned()
    } else if direct == 0 {
        format!("{files} changed, but what the packages use didn't.")
    } else if dependents == 0 {
        format!("{files} changed in {}.", counted(direct, "package"))
    } else {
        let others = if dependents == 1 {
            "1 other depends".to_owned()
        } else {
            format!("{dependents} others depend")
        };
        format!(
            "{files} changed in {}, which {others} on.",
            counted(direct, "package")
        )
    };
    format!("{compared}: {what}")
}
