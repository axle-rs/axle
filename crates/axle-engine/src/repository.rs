use std::collections::{HashMap, HashSet};
use std::path::Path;

use axle_config::{Config, Contributed, PluginEntry, Root, Warning};
use axle_plugin::{Answers, Known};
use axle_repository::{Kind, Links, Package, PackageKind, PluginLockfile, RelativePath, Workspace};

use crate::failed::Failed;

struct Asked {
    plugin: String,
    answers: Answers,
}

fn read(workspace: &Workspace, root: Root, extra: &[&str]) -> Result<Config, Failed> {
    let folders: Vec<&str> = workspace
        .packages
        .iter()
        .map(|package| package.path.as_str())
        .chain(extra.iter().copied())
        .collect();
    Ok(axle_config::read_projects(&workspace.root, root, &folders)?)
}

fn package(name: String, folder: &str, kind: PackageKind) -> Package {
    Package {
        name,
        path: RelativePath::new(Path::new(folder)),
        kind,
        scripts: Vec::new(),
        dependencies: Vec::new(),
        tags: Vec::new(),
        ranges: Vec::new(),
        resolved: Vec::new(),
        plugin: None,
    }
}

fn conflict(plugin: &str, project: &str, reason: &str) -> Failed {
    Failed::new(
        "plugin-project-conflict",
        &format!("the plugin {plugin} found a project {project}, but {reason}"),
        "Rename or move one of the two, or change the plugin's settings so it leaves that folder alone.",
    )
}

fn mistake(plugin: &str, reason: &str) -> Failed {
    Failed::new(
        "plugin-answer-has-a-mistake",
        &format!("the plugin {plugin} answered with a mistake while finding projects: {reason}"),
        "Update the plugin, or tell its authors.",
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plugins {
    Required,
    Optional,
}

struct Skipped {
    plugin: String,
    failed: Failed,
}

impl Plugins {
    fn tolerate(
        self,
        plugin: &str,
        failed: Failed,
        skipped: &mut Vec<Skipped>,
    ) -> Result<(), Failed> {
        match self {
            Self::Required => Err(failed),
            Self::Optional => {
                skipped.push(Skipped {
                    plugin: plugin.to_owned(),
                    failed,
                });
                Ok(())
            }
        }
    }
}

fn ask(
    workspace: &Workspace,
    entries: &[PluginEntry],
    known: &[Known],
    plugins: Plugins,
    skipped: &mut Vec<Skipped>,
) -> Result<Vec<Asked>, Failed> {
    let repository = axle_plugin::Repository::new(workspace.root.clone());
    let mut asked = Vec::new();
    for entry in entries {
        let answers = crate::plugins::plugin(&workspace.root, entry)
            .and_then(|plugin| axle_plugin::ask(&plugin, &repository, known).map_err(Failed::from));
        match answers {
            Ok(answers) => asked.push(Asked {
                plugin: entry.name.clone(),
                answers,
            }),
            Err(failed) => plugins.tolerate(&entry.name, failed, skipped)?,
        }
    }
    Ok(asked)
}

fn trusted(
    asked: &mut Vec<Asked>,
    known: &[Known],
    plugins: Plugins,
    skipped: &mut Vec<Skipped>,
) -> Result<Vec<Package>, Failed> {
    loop {
        match discovered(asked, known) {
            Ok(found) => return Ok(found),
            Err((plugin, failed)) => {
                asked.retain(|asked| asked.plugin != plugin);
                plugins.tolerate(&plugin, failed, skipped)?;
            }
        }
    }
}

fn discovered(asked: &[Asked], known: &[Known]) -> Result<Vec<Package>, (String, Failed)> {
    let mut names: HashSet<&str> = known.iter().map(|project| project.name.as_str()).collect();
    let mut folders: HashMap<&str, &str> = known
        .iter()
        .map(|project| (axle_paths::prefix(&project.folder), project.name.as_str()))
        .collect();
    let mut packages = Vec::new();
    for Asked { plugin, answers } in asked {
        for project in &answers.projects {
            if names.contains(project.name.as_str()) {
                return Err((
                    plugin.clone(),
                    conflict(
                        plugin,
                        &project.name,
                        "another project already has that name",
                    ),
                ));
            }
            let folder = axle_paths::prefix(&project.folder);
            if let Some(owner) = folders.get(folder) {
                return Err((
                    plugin.clone(),
                    conflict(
                        plugin,
                        &project.name,
                        &format!("its folder {folder} is already the project {owner}"),
                    ),
                ));
            }
            names.insert(&project.name);
            folders.insert(folder, &project.name);
            let mut found = package(project.name.clone(), folder, PackageKind::Plugin);
            found.dependencies.clone_from(&project.dependencies);
            found.resolved = project
                .lockfile
                .iter()
                .map(|resolved| format!("{plugin}:{}@{}", resolved.name, resolved.version))
                .collect();
            found.plugin = Some(plugin.clone());
            packages.push(found);
        }
    }
    for found in &packages {
        if let Some(missing) = found
            .dependencies
            .iter()
            .find(|name| !names.contains(name.as_str()))
        {
            let plugin = found.plugin.clone().unwrap_or_default();
            let failed = mistake(
                &plugin,
                &format!(
                    "{} depends on {missing}, a project Axle doesn't know",
                    found.name
                ),
            );
            return Err((plugin, failed));
        }
    }
    Ok(packages)
}

fn depend(workspace: &mut Workspace, edges: Vec<(String, String)>) {
    let positions: HashMap<String, usize> = workspace
        .positions()
        .into_iter()
        .map(|(name, position)| (name.to_owned(), position))
        .collect();
    for (from, to) in edges {
        if let Some(&position) = positions.get(&from) {
            let package = &mut workspace.packages[position];
            if from != to && !package.dependencies.contains(&to) {
                package.dependencies.push(to);
            }
        }
    }
}

fn unknown_settings(root: &Path, entry: &PluginEntry) -> Vec<Warning> {
    if entry.settings.is_empty() {
        return Vec::new();
    }
    let Some(known) = crate::plugins::plugin(root, entry)
        .ok()
        .and_then(|plugin| axle_plugin::Manifest::read(&entry.name, &plugin.folder).ok())
        .and_then(|(manifest, _)| manifest.settings)
    else {
        return Vec::new();
    };
    let hint = if known.is_empty() {
        format!(
            "Take it out of [plugins.{}] in axle.toml; the plugin has no settings.",
            entry.name
        )
    } else {
        let quoted: Vec<String> = known.iter().map(|name| format!("`{name}`")).collect();
        format!(
            "Check its name in [plugins.{}] in axle.toml; the plugin's settings are {}.",
            entry.name,
            quoted.join(", ")
        )
    };
    entry
        .settings
        .keys()
        .filter(|setting| !known.contains(setting))
        .map(|setting| Warning::UnknownSetting {
            plugin: entry.name.clone(),
            setting: setting.clone(),
            hint: hint.clone(),
        })
        .collect()
}

#[derive(Default)]
struct Plugged {
    contributed: Vec<Contributed>,
    edges: Vec<(String, String)>,
    lockfiles: Vec<PluginLockfile>,
}

fn plugged(
    workspace: &Workspace,
    entries: &[PluginEntry],
    config: &mut Config,
    projects: &mut Vec<Package>,
    plugins: Plugins,
) -> Result<Plugged, Failed> {
    let known: Vec<Known> = workspace
        .packages
        .iter()
        .chain(projects.iter())
        .map(|package| Known {
            name: package.name.clone(),
            folder: package.path.as_str().to_owned(),
        })
        .collect();
    let mut skipped = Vec::new();
    let mut asked = ask(workspace, entries, &known, plugins, &mut skipped)?;
    let found = trusted(&mut asked, &known, plugins, &mut skipped)?;
    if !found.is_empty() {
        let folders: Vec<&str> = found.iter().map(|package| package.path.as_str()).collect();
        *config = read(
            workspace,
            axle_config::read_root(&workspace.root)?,
            &folders,
        )?;
    }
    config
        .warnings
        .extend(
            skipped
                .into_iter()
                .map(|Skipped { plugin, failed }| Warning::PluginSkipped {
                    plugin,
                    problem: failed.message,
                    hint: failed.hint,
                }),
        );
    for entry in entries {
        config
            .warnings
            .extend(unknown_settings(&workspace.root, entry));
    }
    let contributed = contributed(&asked, &known, &found);
    projects.extend(found);
    for entry in &mut config.plugins {
        if let Some(Asked { answers, .. }) = asked.iter().find(|asked| asked.plugin == entry.name) {
            entry.capabilities.clone_from(&answers.capabilities);
        }
    }
    let lockfiles = asked
        .iter()
        .flat_map(|Asked { plugin, answers }| {
            answers.lockfiles.iter().map(|file| PluginLockfile {
                plugin: plugin.clone(),
                file: RelativePath::new(Path::new(file)).to_string(),
            })
        })
        .collect();
    Ok(Plugged {
        contributed,
        lockfiles,
        edges: asked
            .into_iter()
            .flat_map(|asked| {
                asked
                    .answers
                    .dependencies
                    .into_iter()
                    .map(|dependency| (dependency.from, dependency.to))
            })
            .collect(),
    })
}

fn contributed(asked: &[Asked], known: &[Known], found: &[Package]) -> Vec<Contributed> {
    let places: HashMap<&str, &str> = known
        .iter()
        .map(|project| (project.name.as_str(), project.folder.as_str()))
        .chain(
            found
                .iter()
                .map(|package| (package.name.as_str(), package.path.as_str())),
        )
        .collect();
    asked
        .iter()
        .flat_map(|Asked { plugin, answers }| {
            answers.tasks.iter().map(|task| Contributed {
                plugin: plugin.clone(),
                project: task.project.clone(),
                folder: places
                    .get(task.project.as_str())
                    .copied()
                    .unwrap_or_default()
                    .to_owned(),
                name: task.name.clone(),
                command: task.command.clone(),
                settings: task.settings.clone(),
            })
        })
        .collect()
}

pub fn configure(workspace: &mut Workspace, plugins: Plugins) -> Result<Config, Failed> {
    let root = axle_config::read_root(&workspace.root)?;
    let entries = root.plugins();
    let mut config = read(workspace, root, &[])?;
    let mut projects: Vec<Package> = config
        .projects
        .iter()
        .map(|project| {
            let mut found = package(project.name.clone(), &project.folder, PackageKind::Project);
            found.scripts.clone_from(&project.tasks);
            found
        })
        .collect();
    let Plugged {
        contributed,
        mut edges,
        lockfiles,
    } = if entries.is_empty() {
        Plugged::default()
    } else {
        plugged(workspace, &entries, &mut config, &mut projects, plugins)?
    };
    config.add_tasks(contributed)?;
    workspace.add_projects(projects)?;
    workspace.plugin_lockfiles = lockfiles;
    if config.scan_imports {
        edges.extend(crate::imports::scanned(
            workspace,
            &config.boundaries.ignore_imports,
        ));
    }
    depend(workspace, edges);
    workspace.link(|package| {
        let folder = package.path.as_str();
        let tags = config.tags(folder);
        let dependencies = config.implicit_dependencies(folder);
        if tags.is_none() && dependencies.is_none() {
            return None;
        }
        Some(Links {
            file: dependencies
                .as_ref()
                .map_or_else(String::new, |found| found.from.to_string()),
            tags: tags.map_or_else(Vec::new, |found| found.value),
            dependencies: dependencies.map_or_else(Vec::new, |found| found.value),
        })
    })?;
    for package in &mut workspace.packages {
        for name in config.commands(package.path.as_str()) {
            if !package.scripts.iter().any(|script| script == name) {
                package.scripts.push(name.to_owned());
            }
        }
    }
    if workspace.kind == Kind::SinglePackage
        && let Some(package) = workspace.packages.first()
    {
        workspace.root_scripts.clone_from(&package.scripts);
    }
    Ok(config)
}
