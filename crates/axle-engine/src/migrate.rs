use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use axle_config::{Config, PluginEntry};
use axle_migrate::Migrated;
use axle_repository::Workspace;

use crate::edits::{self, CONFIG, Change};
use crate::failed::Failed;
use crate::plugins;

const EXTENDS: &str = "extends";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Planned {
    pub changes: Vec<Change>,
    pub lines: Vec<String>,
}

pub fn plan(root: &Path) -> Result<Planned, Failed> {
    let mut planned = Planned::default();
    let mut seen = BTreeSet::new();
    let mut waiting = vec![CONFIG.to_owned()];
    while let Some(file) = waiting.pop() {
        if !seen.insert(file.clone()) {
            continue;
        }
        let Some(before) = edits::read(root, &file, "axle migrate")? else {
            continue;
        };
        waiting.extend(presets(root, &file, &before));
        let Migrated { mut text, changes } =
            axle_migrate::settings(&before).map_err(|reason| mistake(&file, &reason))?;
        planned
            .lines
            .extend(changes.iter().map(|change| format!("{file}: {change}")));
        if file == CONFIG {
            text = plugins_migrated(root, &text, &mut planned.lines)?;
        }
        if text != before {
            planned.changes.push(Change {
                file,
                before: Some(before),
                after: text,
            });
        }
    }
    planned
        .changes
        .sort_by(|one, other| one.file.cmp(&other.file));
    Ok(planned)
}

pub fn upgrade(workspace: &Workspace, config: &Config) -> Result<Planned, Failed> {
    let mut planned = Planned::default();
    let mut owners: BTreeMap<String, String> = BTreeMap::new();
    for upgrade in plugins::upgrades(workspace, config)? {
        for wanted in upgrade.files {
            if let Some(other) = owners.insert(wanted.file.clone(), upgrade.plugin.clone()) {
                return Err(Failed::new(
                    "upgrade-files-conflict",
                    &format!(
                        "the plugins {other} and {} both upgrade {}",
                        upgrade.plugin, wanted.file
                    ),
                    "Leave one of them out of [plugins] in axle.toml while you run axle migrate --upgrade, then put it back and run it again. Nothing was changed.",
                ));
            }
            let before = edits::read(&workspace.root, &wanted.file, "axle migrate")?;
            if before.as_deref() != Some(wanted.contents.as_str()) {
                planned.changes.push(Change {
                    file: wanted.file,
                    before,
                    after: wanted.contents,
                });
            }
        }
        planned.lines.extend(
            upgrade
                .changes
                .iter()
                .map(|change| format!("plugin {}: {change}", upgrade.plugin)),
        );
    }
    planned
        .changes
        .sort_by(|one, other| one.file.cmp(&other.file));
    Ok(planned)
}

fn plugins_migrated(root: &Path, text: &str, lines: &mut Vec<String>) -> Result<String, Failed> {
    let mut text = text.to_owned();
    for table in axle_migrate::plugins(&text).map_err(|reason| mistake(CONFIG, &reason))? {
        let entry = PluginEntry {
            name: table.name.clone(),
            source: table.source.clone(),
            hash: table.hash.clone(),
            timeout: table.timeout,
            settings: table.settings.clone(),
            capabilities: Vec::new(),
        };
        let plugin = plugins::plugin(root, &entry)?;
        let Some(migrated) = axle_plugin::migrate(&plugin, root)? else {
            continue;
        };
        if migrated.changes.is_empty() {
            continue;
        }
        text = axle_migrate::with_plugin_settings(&text, &table, &migrated.settings).map_err(
            |reason| {
                Failed::from(axle_plugin::Error::BadAnswer {
                    plugin: table.name.clone(),
                    doing: "migrating its settings".to_owned(),
                    reason,
                })
            },
        )?;
        lines.extend(
            migrated
                .changes
                .iter()
                .map(|change| format!("{CONFIG}: plugin {}: {change}", table.name)),
        );
    }
    Ok(text)
}

fn presets(root: &Path, file: &str, text: &str) -> Vec<String> {
    let Ok(document) = text.parse::<toml_edit::DocumentMut>() else {
        return Vec::new();
    };
    let Some(names) = document.get(EXTENDS).and_then(toml_edit::Item::as_array) else {
        return Vec::new();
    };
    let base = axle_paths::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    names
        .iter()
        .filter_map(toml_edit::Value::as_str)
        .filter_map(|name| axle_config::preset(&base, &base.join(file), name))
        .filter_map(|found| {
            let relative = found.strip_prefix(&base).ok()?;
            let relative = axle_paths::RelativePath::new(relative).to_string();
            (!relative.split('/').any(|part| part == "node_modules")).then_some(relative)
        })
        .collect()
}

fn mistake(file: &str, reason: &str) -> Failed {
    Failed::new(
        "file-has-a-mistake",
        &format!("{file} has a mistake: {reason}"),
        format!("Fix {file}, then run axle migrate again."),
    )
}
