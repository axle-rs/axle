use std::collections::BTreeMap;
use std::env;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axle_boundaries::{Code, Problem, Severity as Ranked};
use axle_config::{Config, PluginEntry};
pub use axle_plugin::Outcome;
use axle_plugin::{
    BATCH, Batch, CHECK, Described, HOOKS, Plugin, REPORT, SYNC, Session, Severity, Source, Store,
    UPGRADE,
};
use axle_repository::Workspace;
use axle_run::{Batcher, Job, Notice, Stream};
use serde::Serialize;

use crate::failed::Failed;

#[derive(Debug, Default)]
pub struct Running {
    sessions: Vec<Session>,
}

#[must_use]
pub fn store() -> Option<Store> {
    axle_cache::folder(|name| env::var(name).ok()).map(|folder| Store::new(folder.join("plugins")))
}

pub fn plugin(root: &Path, entry: &PluginEntry) -> Result<Plugin, Failed> {
    let folder = axle_plugin::locate(
        &entry.name,
        &Source::parse(&entry.source),
        entry.hash.as_deref(),
        root,
        store().as_ref(),
    )?;
    Ok(Plugin {
        name: entry.name.clone(),
        folder,
        settings: entry.settings.clone(),
        timeout: entry
            .timeout
            .map_or(axle_plugin::DEFAULT_TIMEOUT, Duration::from_secs),
    })
}

pub fn start(root: &Path, config: &Config) -> Result<Running, Failed> {
    let sessions = config
        .plugins
        .iter()
        .filter(|entry| {
            entry
                .capabilities
                .iter()
                .any(|capability| capability == REPORT || capability == HOOKS)
        })
        .map(|entry| Ok::<_, Failed>(Session::start(&plugin(root, entry)?, root)?))
        .collect::<Result<_, _>>()?;
    Ok(Running { sessions })
}

pub fn batchers(
    root: &Path,
    config: &Config,
) -> Result<BTreeMap<String, Arc<dyn Batcher>>, Failed> {
    config
        .plugins
        .iter()
        .filter(|entry| {
            entry
                .capabilities
                .iter()
                .any(|capability| capability == BATCH)
        })
        .map(|entry| {
            let batch = Batch::new(plugin(root, entry)?, root.to_path_buf());
            Ok((
                entry.name.clone(),
                Arc::new(Batching(batch)) as Arc<dyn Batcher>,
            ))
        })
        .collect()
}

#[derive(Debug)]
struct Batching(Batch);

impl Batcher for Batching {
    fn run(
        &self,
        jobs: &[Job],
        output: &mut dyn FnMut(usize, Stream, Vec<u8>),
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<i32>, String> {
        let names: Vec<&str> = jobs.iter().map(|job| job.task.as_str()).collect();
        let mut print = |position: usize, stderr: bool, line: String| {
            let stream = if stderr {
                Stream::Stderr
            } else {
                Stream::Stdout
            };
            output(position, stream, line.into_bytes());
        };
        self.0
            .run(jobs, &names, &mut print, stopped)
            .map_err(|error| error.to_string())
    }
}

impl Running {
    pub fn before(&mut self, tasks: &[String]) -> Result<(), Failed> {
        for session in &mut self.sessions {
            session.before(tasks)?;
        }
        Ok(())
    }

    pub fn event(&mut self, event: &impl Serialize) {
        for session in &mut self.sessions {
            session.event(event);
        }
    }

    #[must_use]
    pub fn finish(self, tasks: &[String], status: &str, results: &[Outcome]) -> Vec<Notice> {
        let mut notices = Vec::new();
        for mut session in self.sessions {
            let finished = session
                .finish()
                .and_then(|_| session.after(tasks, status, results));
            match finished {
                Ok(()) => session.end(),
                Err(error) => notices.push(Notice::new(error.code(), &error, error.hint())),
            }
        }
        notices
    }
}

const SYNCING: &str = "syncing files";
const CHECKING: &str = "checking the repository";
const UPGRADING: &str = "upgrading the repository";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub plugin: String,
    pub file: String,
    pub contents: String,
}

fn able<'a>(config: &'a Config, capability: &'a str) -> impl Iterator<Item = &'a PluginEntry> {
    config
        .plugins
        .iter()
        .filter(move |entry| entry.capabilities.iter().any(|found| found == capability))
}

#[must_use]
pub fn syncs(config: &Config) -> bool {
    able(config, SYNC).next().is_some()
}

fn described(workspace: &Workspace, chosen: &[bool]) -> Vec<Described> {
    workspace
        .packages
        .iter()
        .zip(chosen)
        .filter(|(_, chosen)| **chosen)
        .map(|(package, _)| Described {
            name: package.name.clone(),
            folder: package.path.as_str().to_owned(),
            kind: serde_json::to_value(package.kind)
                .ok()
                .and_then(|kind| kind.as_str().map(ToOwned::to_owned))
                .unwrap_or_default(),
            tags: package.tags.clone(),
            dependencies: package.dependencies.clone(),
        })
        .collect()
}

fn bad(plugin: &str, doing: &str, reason: String) -> Failed {
    axle_plugin::Error::BadAnswer {
        plugin: plugin.to_owned(),
        doing: doing.to_owned(),
        reason,
    }
    .into()
}

fn contained(plugin: &str, doing: &str, path: &str) -> Result<String, Failed> {
    let inside = if path.starts_with(['/', '\\']) {
        None
    } else {
        axle_generate::inside("", path)
    };
    inside.ok_or_else(|| {
        bad(
            plugin,
            doing,
            format!("{path} isn't a file inside the repository, or it's inside .git"),
        )
    })
}

pub fn wanted(workspace: &Workspace, config: &Config) -> Result<Vec<Wanted>, Failed> {
    let projects = described(workspace, &vec![true; workspace.packages.len()]);
    let mut wanted = Vec::new();
    for entry in able(config, SYNC) {
        let files =
            axle_plugin::sync(&plugin(&workspace.root, entry)?, &workspace.root, &projects)?;
        for file in files {
            wanted.push(Wanted {
                plugin: entry.name.clone(),
                file: contained(&entry.name, SYNCING, &file.path)?,
                contents: file.contents,
            });
        }
    }
    Ok(wanted)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upgrade {
    pub plugin: String,
    pub files: Vec<Wanted>,
    pub changes: Vec<String>,
}

#[must_use]
pub fn upgrades_anything(config: &Config) -> bool {
    able(config, UPGRADE).next().is_some()
}

pub fn upgrades(workspace: &Workspace, config: &Config) -> Result<Vec<Upgrade>, Failed> {
    let projects = described(workspace, &vec![true; workspace.packages.len()]);
    let mut found = Vec::new();
    for entry in able(config, UPGRADE) {
        let upgraded =
            axle_plugin::upgrade(&plugin(&workspace.root, entry)?, &workspace.root, &projects)?;
        let files = upgraded
            .files
            .into_iter()
            .map(|file| {
                Ok(Wanted {
                    plugin: entry.name.clone(),
                    file: contained(&entry.name, UPGRADING, &file.path)?,
                    contents: file.contents,
                })
            })
            .collect::<Result<_, Failed>>()?;
        found.push(Upgrade {
            plugin: entry.name.clone(),
            files,
            changes: upgraded.changes,
        });
    }
    Ok(found)
}

pub fn violations(
    workspace: &Workspace,
    config: &Config,
    chosen: &[bool],
) -> Result<Vec<Problem>, Failed> {
    let projects = described(workspace, chosen);
    let folders = workspace.folders();
    let positions = workspace.positions();
    let mut problems = Vec::new();
    for entry in able(config, CHECK) {
        let found =
            axle_plugin::check(&plugin(&workspace.root, entry)?, &workspace.root, &projects)?;
        for violation in found {
            let file = violation
                .file
                .as_deref()
                .map(|file| contained(&entry.name, CHECKING, file))
                .transpose()?;
            let owner = match &violation.project {
                Some(name) => Some(*positions.get(name.as_str()).ok_or_else(|| {
                    bad(
                        &entry.name,
                        CHECKING,
                        format!(
                            "the rule {} names {name}, a project Axle doesn't know",
                            violation.rule
                        ),
                    )
                })?),
                None => file.as_deref().and_then(|file| folders.owner(file)),
            };
            if owner.is_some_and(|owner| !chosen[owner]) {
                continue;
            }
            let project = owner.map(|owner| workspace.packages[owner].name.clone());
            let line = violation.line.filter(|_| file.is_some());
            let place = match (&file, line) {
                (Some(file), Some(line)) => Some(format!("{file}:{line}")),
                (Some(file), None) => Some(file.clone()),
                (None, _) => project.clone(),
            };
            let named = format!("{}/{}", entry.name, violation.rule);
            problems.push(Problem {
                code: Code::PluginRuleBroken,
                severity: match violation.severity {
                    Severity::Error => Ranked::Error,
                    Severity::Warning => Ranked::Warning,
                },
                plugin: Some(entry.name.clone()),
                rule: Some(violation.rule.clone()),
                project: project.unwrap_or_default(),
                file: file.unwrap_or_default(),
                line,
                message: place.map_or_else(
                    || format!("{} ({named})", violation.message),
                    |place| format!("{place}: {} ({named})", violation.message),
                ),
                hint: violation.hint.unwrap_or_else(|| {
                    format!(
                        "Fix it, or change the rule {} under [plugins.{}] in axle.toml.",
                        violation.rule, entry.name
                    )
                }),
            });
        }
    }
    Ok(problems)
}
