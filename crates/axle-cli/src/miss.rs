use std::collections::HashSet;
use std::fmt::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, SystemTime};

use axle_cache::{Cache, Mode};
use axle_config::Config;
use axle_engine::Failed;
use axle_engine::caching::{self, Prepared};
use axle_hash::{Change, Difference, differences};
use axle_repository::Workspace;
use axle_task_graph::{Plan, Request, Task, TaskKind};

use crate::arguments::Caching;
use crate::cache::ago;
use crate::output::{self, joined_or};
use crate::repository::{self, Plugins};
use crate::settings;

const SHOWN: usize = 10;

pub(crate) fn why(task: &str) -> ExitCode {
    output::finish(explain(task), false)
}

fn explain(task: &str) -> Result<String, Failed> {
    if !task.contains('#') || task.starts_with('#') || task.ends_with('#') {
        return Err(Failed::new(
            "not-one-packages-task",
            &format!("{task} isn't one package's task"),
            format!("Name the package and the script, such as axle why miss web#{task}."),
        ));
    }
    let (workspace, config) = repository::configured(Plugins::Required)?;
    let request = Request {
        tasks: vec![task.to_owned()],
        ..Request::default()
    };
    let plan = axle_task_graph::plan(&workspace, &config, &request).map_err(Failed::from)?;
    let prepared = read_only(&workspace, &config, &plan, &request)?;
    let Some((place, named)) = plan
        .tasks
        .iter()
        .enumerate()
        .find(|(_, planned)| planned.requested)
    else {
        return Ok(format!("{task} has nothing to run."));
    };
    if let Some(reason) = never_cached(named) {
        return Ok(format!(
            "{task} never comes from the cache, because {reason}."
        ));
    }
    let Some(cache) = &prepared.cache else {
        return Ok(format!(
            "{task} can't come from the cache, because the cache can't be used."
        ));
    };
    if caching::status(&prepared, place) == "hit" {
        return Ok(format!(
            "{task} would come from the cache: nothing it depends on changed since its last cached run."
        ));
    }
    let Some(last) = cache.last(&workspace.root, task) else {
        return Ok(format!(
            "{task} has no cached run in this checkout yet, so there is nothing to compare with. It is stored the next time it passes."
        ));
    };
    let compared = Compared {
        cache,
        root: &workspace.root,
        plan: &plan,
        prepared: &prepared,
    };
    let lines = compared.reasons(place, &mut HashSet::new());
    Ok(changed_since(task, last.meta.created, &lines))
}

fn read_only(
    workspace: &Workspace,
    config: &Config,
    plan: &Plan,
    request: &Request,
) -> Result<Prepared, Failed> {
    let mut settings = settings::caching(
        &Caching {
            force: false,
            cache: None,
            env_mode: None,
        },
        config,
    )?;
    settings.mode = Mode {
        read: true,
        write: false,
    };
    let mut prepared = caching::prepare(workspace, config, plan, request, &[], &settings)?;
    caching::settle_all(&mut prepared, &workspace.root)?;
    for notice in &prepared.warnings {
        axle_ui::warning(&notice.message, &notice.hint);
    }
    Ok(prepared)
}

fn never_cached(task: &Task) -> Option<String> {
    if task.kind == TaskKind::LongRunning {
        return Some(format!("{} is a long-running script", task.id.script));
    }
    if task.config.interactive() {
        return Some("it reads from the terminal".to_owned());
    }
    task.config
        .cache
        .as_ref()
        .filter(|found| !found.value)
        .map(|found| format!("{} sets cache = false for it", found.from))
}

fn changed_since(task: &str, created: u64, lines: &[String]) -> String {
    let since = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .saturating_sub(Duration::from_secs(created));
    let mut text = format!(
        "{task} will run because its inputs changed since its last cached run, {}:\n",
        ago(since)
    );
    let more = lines.len().saturating_sub(SHOWN);
    for line in lines.iter().take(SHOWN) {
        let _ = write!(text, "\n  {line}");
    }
    if more > 0 {
        let _ = write!(text, "\n  and {more} more");
    }
    text
}

struct Compared<'a> {
    cache: &'a Cache,
    root: &'a Path,
    plan: &'a Plan,
    prepared: &'a Prepared,
}

impl Compared<'_> {
    fn reasons(&self, place: usize, explained: &mut HashSet<usize>) -> Vec<String> {
        let task = &self.plan.tasks[place];
        let name = task.id.to_string();
        let (Some(current), Some(last)) = (
            self.prepared.tasks[place].inputs(),
            self.cache.last(self.root, &name),
        ) else {
            return vec![format!("{name} has no cached run to compare with")];
        };
        let mut lines = Vec::new();
        for difference in differences(&last.meta.inputs, current) {
            match difference {
                Difference::Dependency {
                    task: dependency,
                    change: Change::Changed,
                } => {
                    let found = task
                        .waits_for
                        .iter()
                        .copied()
                        .find(|&other| self.plan.tasks[other].id.to_string() == dependency);
                    match found {
                        Some(other) if explained.insert(other) => lines.extend(
                            self.reasons(other, explained)
                                .into_iter()
                                .map(|line| format!("{line}, through {dependency}")),
                        ),
                        Some(_) => {}
                        None => lines.push(format!("{dependency} changed")),
                    }
                }
                difference => lines.push(describe(&difference)),
            }
        }
        lines
    }
}

fn describe(difference: &Difference) -> String {
    let change = |change: &Change, added: &str, changed: &str, removed: &str| match change {
        Change::Added => added.to_owned(),
        Change::Changed => changed.to_owned(),
        Change::Removed => removed.to_owned(),
    };
    match difference {
        Difference::File { path, change: how } => {
            format!(
                "{path} {}",
                change(how, "was added", "changed", "was removed")
            )
        }
        Difference::Variable { name, change: how } => {
            format!("{name} {}", change(how, "was set", "changed", "was unset"))
        }
        Difference::Command {
            command,
            change: how,
        } => format!(
            "the output of `{command}` {}",
            change(how, "is now an input", "changed", "is no longer an input")
        ),
        Difference::Dependency { task, change: how } => format!(
            "{} {task}",
            change(
                how,
                "it now waits for",
                "a change in",
                "it no longer waits for"
            )
        ),
        Difference::Version {
            name,
            before,
            after,
        } => {
            format!(
                "{name} {} → {}",
                joined_or(before, "nothing"),
                joined_or(after, "nothing")
            )
        }
        Difference::Arguments { before, after } => format!(
            "the arguments changed from \"{}\" to \"{}\"",
            before.join(" "),
            after.join(" ")
        ),
        Difference::Setting {
            what,
            before,
            after,
        } => format!("{what} changed from {before} to {after}"),
    }
}

#[cfg(test)]
mod tests {
    use axle_hash::{Change, Difference};

    use super::describe;

    #[test]
    fn describes_every_kind_of_difference() {
        let file = |change| Difference::File {
            path: "src/a.ts".to_owned(),
            change,
        };
        let variable = |change| Difference::Variable {
            name: "API_URL".to_owned(),
            change,
        };
        let dependency = |change| Difference::Dependency {
            task: "ui#build".to_owned(),
            change,
        };
        let command = |change| Difference::Command {
            command: "node --version".to_owned(),
            change,
        };
        let list = |items: &[&str]| items.iter().map(|&item| item.to_owned()).collect();
        let cases = [
            (file(Change::Added), "src/a.ts was added"),
            (file(Change::Changed), "src/a.ts changed"),
            (file(Change::Removed), "src/a.ts was removed"),
            (variable(Change::Added), "API_URL was set"),
            (variable(Change::Changed), "API_URL changed"),
            (variable(Change::Removed), "API_URL was unset"),
            (
                command(Change::Added),
                "the output of `node --version` is now an input",
            ),
            (
                command(Change::Changed),
                "the output of `node --version` changed",
            ),
            (
                command(Change::Removed),
                "the output of `node --version` is no longer an input",
            ),
            (dependency(Change::Added), "it now waits for ui#build"),
            (dependency(Change::Changed), "a change in ui#build"),
            (
                dependency(Change::Removed),
                "it no longer waits for ui#build",
            ),
            (
                Difference::Version {
                    name: "is-odd".to_owned(),
                    before: list(&["3.0.0"]),
                    after: list(&["3.0.1"]),
                },
                "is-odd 3.0.0 → 3.0.1",
            ),
            (
                Difference::Version {
                    name: "is-even".to_owned(),
                    before: list(&[]),
                    after: list(&["1.0.0", "2.0.0"]),
                },
                "is-even nothing → 1.0.0, 2.0.0",
            ),
            (
                Difference::Arguments {
                    before: list(&["--watch"]),
                    after: list(&["--mode", "test"]),
                },
                "the arguments changed from \"--watch\" to \"--mode test\"",
            ),
            (
                Difference::Setting {
                    what: "the package manager",
                    before: "pnpm".to_owned(),
                    after: "npm".to_owned(),
                },
                "the package manager changed from pnpm to npm",
            ),
        ];
        for (difference, expected) in cases {
            assert_eq!(describe(&difference), expected);
        }
    }
}
