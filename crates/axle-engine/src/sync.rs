use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;

use axle_config::Config;
use axle_repository::Workspace;
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstNode, CstRootNode};

use crate::edits::{self, Change};
use crate::failed::Failed;

const TSCONFIG: &str = "tsconfig.json";
const REFERENCES: &str = "references";
const PATH: &str = "path";

const REFERENCES_SETTING: &str = "typescriptReferences under [sync]";

#[must_use]
pub fn wanted(config: &Config) -> bool {
    config.sync.typescript_references || crate::plugins::syncs(config)
}

pub fn plan(workspace: &Workspace, config: &Config) -> Result<Vec<Change>, Failed> {
    let mut changes = references(workspace, config)?;
    let mut owners: BTreeMap<String, String> = changes
        .iter()
        .map(|change| (change.file.clone(), REFERENCES_SETTING.to_owned()))
        .collect();
    for wanted in crate::plugins::wanted(workspace, config)? {
        let owner = format!("the plugin {}", wanted.plugin);
        if let Some(other) = owners.insert(wanted.file.clone(), owner.clone()) {
            return Err(Failed::new(
                "sync-files-conflict",
                &format!("{other} and {owner} both want to write {}", wanted.file),
                "Change the settings of one of them so that only one writes the file.",
            ));
        }
        let before = edits::read(&workspace.root, &wanted.file, "axle sync")?;
        if before.as_deref() != Some(wanted.contents.as_str()) {
            changes.push(Change {
                file: wanted.file,
                before,
                after: wanted.contents,
            });
        }
    }
    changes.sort_by(|one, other| one.file.cmp(&other.file));
    Ok(changes)
}

fn references(workspace: &Workspace, config: &Config) -> Result<Vec<Change>, Failed> {
    if !config.sync.typescript_references {
        return Ok(Vec::new());
    }
    let mut typed: Vec<(&str, String)> = workspace
        .packages
        .iter()
        .map(|package| (package.name.as_str(), package.path.to_string()))
        .filter(|(_, folder)| workspace.root.join(folder).join(TSCONFIG).is_file())
        .collect();
    typed.sort_by(|(_, one), (_, other)| one.cmp(other));
    let folders: BTreeSet<&str> = typed.iter().map(|(_, folder)| folder.as_str()).collect();
    let mut changes = Vec::new();
    for package in &workspace.packages {
        let base = package.path.to_string();
        if !folders.contains(base.as_str()) {
            continue;
        }
        let wanted: BTreeSet<&str> = package
            .dependencies
            .iter()
            .filter_map(|dependency| {
                typed
                    .iter()
                    .find(|(name, _)| name == dependency)
                    .map(|(_, folder)| folder.as_str())
            })
            .collect();
        changes.extend(changed(workspace, &base, &wanted, &folders, true)?);
    }
    if !folders.contains("") {
        changes.extend(changed(workspace, "", &folders, &folders, false)?);
    }
    Ok(changes)
}

fn changed(
    workspace: &Workspace,
    base: &str,
    wanted: &BTreeSet<&str>,
    folders: &BTreeSet<&str>,
    create: bool,
) -> Result<Option<Change>, Failed> {
    let file = edits::joined(base, TSCONFIG);
    let before = match fs::read_to_string(workspace.root.join(&file)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(Failed::new(
                "could-not-read",
                &format!("couldn't read {file}: {error}"),
                format!("Check that {file} can be read, then run axle sync again."),
            ));
        }
    };
    let root = CstRootNode::parse(&before, &ParseOptions::default())
        .map_err(|error| mistake(&file, &error.kind().to_string()))?;
    let top = root
        .object_value()
        .ok_or_else(|| mistake(&file, "the file must hold one object"))?;
    let references = match top.get(REFERENCES) {
        Some(property) => property
            .value()
            .and_then(|value| value.as_array())
            .ok_or_else(|| mistake(&file, "references must be a list"))?,
        None if create && !wanted.is_empty() => top
            .array_value_or_create(REFERENCES)
            .ok_or_else(|| mistake(&file, "references must be a list"))?,
        None => return Ok(None),
    };
    let mut seen = BTreeSet::new();
    for element in references.elements() {
        let Some(folder) = element
            .as_object()
            .and_then(|reference| reference.get(PATH))
            .and_then(|path| path.value())
            .and_then(|path| path.as_string_lit())
            .and_then(|path| path.decoded_value().ok())
            .and_then(|path| target(base, &path))
        else {
            continue;
        };
        if folder == base || !folders.contains(folder.as_str()) {
            continue;
        }
        if !wanted.contains(folder.as_str()) || !seen.insert(folder) {
            element.remove();
        }
    }
    let objects: Vec<String> = references
        .elements()
        .iter()
        .filter(|element| element.as_object().is_some())
        .map(ToString::to_string)
        .collect();
    let one_line = !objects.is_empty() && objects.iter().all(|object| !object.contains('\n'));
    for folder in wanted {
        if !seen.contains(*folder) {
            let added = references.append(CstInputValue::Object(vec![(
                PATH.to_owned(),
                CstInputValue::String(relative(base, folder)),
            )]));
            if one_line {
                flattened(&added);
            }
        }
    }
    let mut after = root.to_string();
    if after == before {
        return Ok(None);
    }
    if !after.ends_with('\n') {
        after.push('\n');
    }
    Ok(Some(Change {
        file,
        before: Some(before),
        after,
    }))
}

fn flattened(object: &CstNode) {
    let mut trailing = None;
    for child in object.children() {
        if let Some(newline) = child.as_newline() {
            newline.remove();
        } else if let Some(space) = child.as_whitespace() {
            space.set_value(" ".to_owned());
        } else {
            let text = child.to_string();
            if text == "," {
                trailing = Some(child);
            } else if text != "}" {
                trailing = None;
            }
        }
    }
    if let Some(comma) = trailing {
        comma.remove();
    }
}

fn target(base: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    if parts
        .last()
        .is_some_and(|last| last.to_ascii_lowercase().ends_with(".json"))
    {
        parts.pop();
    }
    Some(parts.join("/"))
}

fn relative(base: &str, folder: &str) -> String {
    let from: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    let to: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let shared = from
        .iter()
        .zip(&to)
        .take_while(|(one, other)| one == other)
        .count();
    let mut parts = vec![".."; from.len() - shared];
    parts.extend(&to[shared..]);
    if from.is_empty() {
        format!("./{}", parts.join("/"))
    } else {
        parts.join("/")
    }
}

fn mistake(file: &str, reason: &str) -> Failed {
    Failed::new(
        "file-has-a-mistake",
        &format!("{file} has a mistake: {reason}"),
        format!("Fix {file}, then run axle sync again."),
    )
}
