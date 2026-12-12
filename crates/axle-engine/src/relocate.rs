use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use axle_generate::Error;
use axle_globwalk::Matcher;
use axle_repository::{Package, Workspace};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::CstRootNode;

use crate::edits::{self, Change};
use crate::failed::Failed;

pub const MOVE: &str = "move";
pub const REMOVE: &str = "remove";
pub const MOVE_DESCRIPTION: &str =
    "Move a package to another folder, and update the paths that point into it";
pub const REMOVE_DESCRIPTION: &str = "Remove a package that nothing depends on";
const PREFIXES: [&str; 3] = ["file:", "link:", "portal:"];
const MANIFESTS: [&str; 5] = [
    "package.json",
    edits::CONFIG,
    "Cargo.toml",
    "go.mod",
    "go.work",
];
const GO: [&str; 2] = ["go.mod", "go.work"];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Relocation {
    pub from: String,
    pub to: Option<String>,
    pub changes: Vec<Change>,
    pub next: Vec<String>,
}

fn invalid(generator: &str, variable: &str, value: &str, reason: &str) -> Failed {
    Error::Invalid {
        generator: generator.to_owned(),
        variable: variable.to_owned(),
        value: value.to_owned(),
        reason: reason.to_owned(),
    }
    .into()
}

fn wrong_folder(to: &str, reason: &str) -> Failed {
    Failed::new(
        "generator-variable-invalid",
        &format!("\"{to}\" can't be the folder for generator {MOVE}: {reason}"),
        "Give another folder with --folder <folder>. Nothing was moved.",
    )
}

fn package<'a>(
    workspace: &'a Workspace,
    generator: &str,
    name: &str,
) -> Result<&'a Package, Failed> {
    let found = workspace
        .packages
        .iter()
        .find(|package| package.name == name)
        .ok_or_else(|| {
            invalid(
                generator,
                "name",
                name,
                "it must be the name of a package in the workspace",
            )
        })?;
    if found.path.as_str().is_empty() || found.path.as_str() == "." {
        return Err(invalid(
            generator,
            "name",
            name,
            "it's the repository's root package",
        ));
    }
    Ok(found)
}

fn normalized(folder: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

fn within(path: &str, folder: &str) -> bool {
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn moved(path: &str, from: &str, to: &str) -> Option<String> {
    if path == from {
        Some(to.to_owned())
    } else {
        path.strip_prefix(from)
            .and_then(|rest| rest.strip_prefix('/'))
            .map(|rest| format!("{to}/{rest}"))
    }
}

fn relative(folder: &str, target: &str, dotted: bool) -> String {
    let from: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let to: Vec<&str> = target.split('/').filter(|part| !part.is_empty()).collect();
    let shared = from
        .iter()
        .zip(&to)
        .take_while(|(one, other)| one == other)
        .count();
    let mut parts = vec![".."; from.len() - shared];
    parts.extend(&to[shared..]);
    let joined = parts.join("/");
    if !dotted || joined.starts_with("..") {
        joined
    } else if joined.is_empty() {
        ".".to_owned()
    } else {
        format!("./{joined}")
    }
}

fn json(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
}

fn rewritten(folder: &str, value: &str, from: &str, to: &str) -> Option<String> {
    let (prefix, path) = PREFIXES
        .iter()
        .find_map(|prefix| value.strip_prefix(prefix).map(|rest| (*prefix, rest)))
        .unwrap_or(("", value));
    if path.is_empty()
        || path.contains(['\\', ':', '\n', '{', '$', '#', '~', '@', ' '])
        || path.starts_with('/')
    {
        return None;
    }
    let dotted = path.starts_with("./") || path.starts_with("../") || path == "." || path == "..";
    let target = normalized(folder, path)?;
    let new_folder = moved(folder, from, to).unwrap_or_else(|| folder.to_owned());
    let new_target = moved(&target, from, to).unwrap_or_else(|| target.clone());
    if new_folder == folder && new_target == target {
        return None;
    }
    let mut result = relative(&new_folder, &new_target, dotted);
    if path.ends_with('/') && !result.ends_with('/') {
        result.push('/');
    }
    let result = format!("{prefix}{result}");
    (result != value).then_some(result)
}

fn strings(text: &str, mut change: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(['"', '\'']) {
        let quote = rest.as_bytes()[start];
        out.push_str(&rest[..=start]);
        rest = &rest[start + 1..];
        let Some(end) = rest.find([char::from(quote), '\n']) else {
            break;
        };
        let inner = &rest[..end];
        if rest.as_bytes()[end] == quote && !inner.contains('\\') {
            out.push_str(&change(inner).unwrap_or_else(|| inner.to_owned()));
        } else {
            out.push_str(inner);
        }
        out.push(char::from(rest.as_bytes()[end]));
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn words(text: &str, mut change: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    for character in text.chars().chain(std::iter::once('\n')) {
        if character.is_whitespace() {
            if word.starts_with("./") || word.starts_with("../") {
                out.push_str(&change(&word).unwrap_or_else(|| word.clone()));
            } else {
                out.push_str(&word);
            }
            word.clear();
            out.push(character);
        } else {
            word.push(character);
        }
    }
    out.pop();
    out
}

fn config_files(workspace: &Workspace) -> Vec<String> {
    let mut folders: Vec<String> = vec![String::new()];
    folders.extend(
        workspace
            .packages
            .iter()
            .map(|package| package.path.to_string())
            .filter(|path| !path.is_empty() && path != "."),
    );
    let mut files = Vec::new();
    for folder in folders {
        let Ok(entries) = fs::read_dir(workspace.root.join(&folder)) else {
            continue;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| {
                MANIFESTS.contains(&name.as_str())
                    || (name.starts_with("tsconfig") || name.starts_with("jsconfig")) && json(name)
            })
            .collect();
        names.sort();
        files.extend(names.into_iter().map(|name| edits::joined(&folder, &name)));
    }
    files
}

fn parent(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn read(workspace: &Workspace, file: &str, generator: &str) -> Result<String, Failed> {
    fs::read_to_string(workspace.root.join(file))
        .map_err(|error| edits::unreadable(file, &error, &format!("axle generate {generator}")))
}

fn imports(
    workspace: &Workspace,
    from: &str,
    to: &str,
) -> Result<BTreeMap<String, (String, String)>, Failed> {
    let mut edited = BTreeMap::new();
    for (file, specifiers) in axle_imports::imports(&workspace.root) {
        let folder = parent(&file);
        let replaced: Vec<(String, String)> = specifiers
            .iter()
            .filter(|specifier| specifier.starts_with("./") || specifier.starts_with("../"))
            .filter_map(|specifier| {
                rewritten(folder, specifier, from, to).map(|new| (specifier.clone(), new))
            })
            .collect();
        if replaced.is_empty() {
            continue;
        }
        let before = read(workspace, &file, MOVE)?;
        let mut after = before.clone();
        for (old, new) in &replaced {
            for quote in ['\'', '"', '`'] {
                after = after.replace(
                    &format!("{quote}{old}{quote}"),
                    &format!("{quote}{new}{quote}"),
                );
            }
        }
        if after != before {
            edited.insert(file, (before, after));
        }
    }
    Ok(edited)
}

pub fn plan_move(
    workspace: &Workspace,
    name: &str,
    to: Option<&str>,
) -> Result<Relocation, Failed> {
    let found = package(workspace, MOVE, name)?;
    let from = found.path.to_string();
    let to = to.map(|to| to.trim_end_matches('/')).ok_or_else(|| {
        Failed::new(
            "generator-variable-missing",
            &format!("generator {MOVE} needs the folder to move {name} to, and none was given"),
            "Give one with --folder.",
        )
    })?;
    let to = axle_generate::inside("", to)
        .filter(|to| !to.is_empty())
        .ok_or_else(|| wrong_folder(to, "it must be a folder inside the workspace"))?;
    if to == from {
        return Err(wrong_folder(&to, "the package is already there"));
    }
    if within(&to, &from) {
        return Err(wrong_folder(&to, "it's inside the package itself"));
    }
    if fs::read_dir(workspace.root.join(&to)).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err(Failed::new(
            "generated-file-exists",
            &format!("{to} is already there"),
            "axle generate never overwrites a file. Give another --folder. Nothing was written.",
        ));
    }
    let patterns: Vec<&str> = workspace.patterns.iter().map(String::as_str).collect();
    if !patterns.is_empty()
        && !Matcher::new(patterns.iter().copied()).is_ok_and(|matcher| matcher.matches(&to))
    {
        return Err(wrong_folder(
            &to,
            "it isn't in a folder the workspace lists; add it to the workspace first",
        ));
    }
    let mut edited = imports(workspace, &from, &to)?;
    for file in config_files(workspace) {
        let before = read(workspace, &file, MOVE)?;
        let folder = parent(&file);
        let change = |value: &str| rewritten(folder, value, &from, &to);
        let after = if GO.iter().any(|name| file.rsplit('/').next() == Some(name)) {
            words(&before, change)
        } else {
            strings(&before, change)
        };
        if after != before {
            edited.insert(file, (before, after));
        }
    }
    let changes = edited
        .into_iter()
        .map(|(file, (before, after))| Change {
            file: moved(&file, &from, &to).unwrap_or(file),
            before: Some(before),
            after,
        })
        .collect();
    Ok(Relocation {
        from,
        to: Some(to),
        changes,
        next: vec![format!(
            "Run {} install so the lockfile follows the move.",
            workspace.package_manager.program()
        )],
    })
}

fn dependents(workspace: &Workspace, name: &str) -> Vec<String> {
    workspace
        .packages
        .iter()
        .filter(|package| {
            package.name != name
                && package
                    .dependencies
                    .iter()
                    .any(|dependency| dependency == name)
        })
        .map(|package| package.name.clone())
        .collect()
}

fn without_references(text: &str, folder: &str, from: &str) -> Option<String> {
    let root = CstRootNode::parse(text, &ParseOptions::default()).ok()?;
    let object = root.object_value()?;
    let inside = |value: &str| normalized(folder, value).is_some_and(|path| within(&path, from));
    if let Some(references) = object
        .get("references")
        .and_then(|property| property.value())
        .and_then(|value| value.as_array())
    {
        for element in references.elements() {
            let points_inside = element
                .as_object()
                .and_then(|reference| reference.get("path"))
                .and_then(|path| path.value())
                .and_then(|path| path.as_string_lit())
                .and_then(|path| path.decoded_value().ok())
                .is_some_and(|path| inside(&path));
            if points_inside {
                element.remove();
            }
        }
    }
    if let Some(paths) = object
        .get("compilerOptions")
        .and_then(|property| property.value())
        .and_then(|value| value.as_object())
        .and_then(|options| options.get("paths"))
        .and_then(|property| property.value())
        .and_then(|value| value.as_object())
    {
        for property in paths.properties() {
            let targets: Vec<String> = property
                .value()
                .and_then(|value| value.as_array())
                .map_or_else(Vec::new, |list| {
                    list.elements()
                        .iter()
                        .filter_map(|element| element.as_string_lit()?.decoded_value().ok())
                        .collect()
                });
            if !targets.is_empty() && targets.iter().all(|target| inside(target)) {
                property.remove();
            }
        }
    }
    let after = root.to_string();
    (after != text).then_some(after)
}

pub fn plan_remove(workspace: &Workspace, name: &str) -> Result<Relocation, Failed> {
    let found = package(workspace, REMOVE, name)?;
    let from = found.path.to_string();
    let depending = dependents(workspace, name);
    if !depending.is_empty() {
        return Err(Failed::new(
            "package-has-dependents",
            &format!(
                "can't remove {name}: {} {} on it",
                depending.join(", "),
                if depending.len() == 1 {
                    "depends"
                } else {
                    "depend"
                }
            ),
            "Take it out of their dependencies first, then run axle generate remove again. Nothing was removed.",
        ));
    }
    let mut changes = Vec::new();
    for file in config_files(workspace) {
        let tsconfig = file
            .rsplit('/')
            .next()
            .is_some_and(|name| json(name) && name != "package.json");
        if within(&file, &from) || !tsconfig {
            continue;
        }
        let before = read(workspace, &file, REMOVE)?;
        if let Some(after) = without_references(&before, parent(&file), &from) {
            changes.push(Change {
                file,
                before: Some(before),
                after,
            });
        }
    }
    let mut next = Vec::new();
    let config = read(workspace, edits::CONFIG, REMOVE).unwrap_or_default();
    if config.contains(&from) || config.contains(name) {
        next.push(format!(
            "{} still mentions {name}; take it out there.",
            edits::CONFIG
        ));
    }
    next.push(format!(
        "Run {} install so the lockfile forgets it.",
        workspace.package_manager.program()
    ));
    Ok(Relocation {
        from,
        to: None,
        changes,
        next,
    })
}

fn not_done(folder: &str, error: &io::Error) -> Failed {
    Failed::new(
        "file-not-written",
        &format!("couldn't change {folder}: {error}"),
        "Check that no program has a file in it open, then run axle generate again.",
    )
}

pub fn apply(workspace: &Workspace, relocation: &Relocation) -> Result<(), Failed> {
    let source = workspace.root.join(&relocation.from);
    match &relocation.to {
        Some(to) => {
            let target = workspace.root.join(to);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| not_done(to, &error))?;
            }
            if target.is_dir() {
                fs::remove_dir(&target).map_err(|error| not_done(to, &error))?;
            }
            fs::rename(&source, &target).map_err(|error| not_done(&relocation.from, &error))?;
        }
        None => fs::remove_dir_all(&source).map_err(|error| not_done(&relocation.from, &error))?,
    }
    edits::write(&workspace.root, &relocation.changes)
}
