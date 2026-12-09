use std::collections::HashMap;
use std::fs;

use axle_config::{Config, Source};
use axle_repository::json;
use axle_repository::{Package, PackageKind, PackageManager, RelativePath, Workspace};
use axle_task_graph::{Plan, TaskKind};
use serde::Serialize;

mod graph;

pub use graph::{Graph, Layout, Node, NodeKind, Placed, layout, svg};

const MANIFEST: &str = "package.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Location {
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository<'a> {
    pub package_manager: PackageManager,
    pub packages: Vec<Project<'a>>,
}

#[derive(Debug, Serialize)]
pub struct Project<'a> {
    pub name: &'a str,
    pub path: &'a RelativePath,
    pub kind: PackageKind,
    pub scripts: &'a [String],
    pub dependencies: &'a [String],
    pub tags: &'a [String],
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub name: String,
    pub command: Option<String>,
    pub description: Option<String>,
    pub persistent: bool,
    pub interactive: bool,
    pub cache: bool,
    pub defined_at: Option<Location>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Planned {
    pub task: String,
    pub package: String,
    pub script: String,
    pub variant: Option<String>,
    pub description: Option<String>,
    pub folder: String,
    pub persistent: bool,
    pub waits_for: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastRun {
    pub at: u64,
    pub duration_ms: u64,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rehearsed {
    #[serde(flatten)]
    pub planned: Planned,
    pub command: Vec<String>,
    pub hash: Option<String>,
    pub cache: &'static str,
    pub last_run: Option<LastRun>,
}

#[must_use]
pub fn repository<'a>(workspace: &'a Workspace, config: &Config) -> Repository<'a> {
    Repository {
        package_manager: workspace.package_manager,
        packages: workspace
            .packages
            .iter()
            .map(|package| Project {
                name: &package.name,
                path: &package.path,
                kind: package.kind,
                scripts: &package.scripts,
                dependencies: &package.dependencies,
                tags: &package.tags,
                tasks: tasks(workspace, config, package),
            })
            .collect(),
    }
}

fn tasks(workspace: &Workspace, config: &Config, package: &Package) -> Vec<Task> {
    let folder = package.path.as_str();
    let manifest = file(folder, MANIFEST);
    let scripts = match package.kind {
        PackageKind::Package => scripts(workspace, &manifest),
        PackageKind::Project | PackageKind::Plugin => HashMap::new(),
    };
    package
        .scripts
        .iter()
        .map(|name| {
            let settings = config.task(folder, name, None);
            let (command, defined_at) = match &settings.command {
                Some(command) => (Some(command.value.clone()), location(&command.from)),
                None => match scripts.get(name.as_str()) {
                    Some((command, line)) => (
                        Some(command.clone()),
                        Some(Location {
                            file: manifest.clone(),
                            line: *line,
                        }),
                    ),
                    None => (None, None),
                },
            };
            Task {
                name: name.clone(),
                command,
                description: settings.description().map(str::to_owned),
                persistent: axle_task_graph::kind(name, &settings) == TaskKind::LongRunning,
                interactive: settings.interactive(),
                cache: settings.cache(),
                defined_at,
            }
        })
        .collect()
}

fn scripts(workspace: &Workspace, manifest: &str) -> HashMap<String, (String, usize)> {
    let Some(parsed) = fs::read_to_string(workspace.root.join(manifest))
        .ok()
        .and_then(|text| json::parse(&text, manifest).ok())
    else {
        return HashMap::new();
    };
    parsed
        .get("scripts")
        .map_or_default(json::Json::entries)
        .iter()
        .filter_map(|(name, value)| Some((name.clone(), (value.as_str()?.to_owned(), value.line))))
        .collect()
}

fn location(source: &Source) -> Option<Location> {
    match source {
        Source::File { path, line } => Some(Location {
            file: path.clone(),
            line: *line,
        }),
        _ => None,
    }
}

fn file(folder: &str, name: &str) -> String {
    if folder == "." {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

#[must_use]
pub fn planned(plan: &Plan) -> Vec<Planned> {
    plan.tasks
        .iter()
        .map(|task| Planned {
            task: task.id.to_string(),
            package: task.id.package.clone(),
            script: task.id.script.clone(),
            variant: task.variant.clone(),
            description: task.config.description().map(str::to_owned),
            folder: task.folder.as_str().to_owned(),
            persistent: task.kind == TaskKind::LongRunning,
            waits_for: plan.names_before(task),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use axle_config::Source;

    use super::{Location, file, location};

    #[test]
    fn names_files_from_the_repository_root() {
        assert_eq!(file(".", "package.json"), "package.json");
        assert_eq!(file("apps/web", "package.json"), "apps/web/package.json");
    }

    #[test]
    fn locates_only_settings_read_from_a_file() {
        let read = Source::File {
            path: "services/api/axle.toml".to_owned(),
            line: 3,
        };
        assert_eq!(
            location(&read),
            Some(Location {
                file: "services/api/axle.toml".to_owned(),
                line: 3
            })
        );
        assert_eq!(location(&Source::Default), None);
        assert_eq!(location(&Source::Flag("--only")), None);
    }
}
