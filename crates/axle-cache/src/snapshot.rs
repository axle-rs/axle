use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use axle_globwalk::Matcher;
use axle_paths::RelativePath;
use serde::{Deserialize, Serialize};

use crate::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub len: u64,
    pub modified: u128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
    stamp: Stamp,
    ignored: bool,
}

#[derive(Debug, Default)]
pub struct Snapshot {
    files: BTreeMap<String, Seen>,
}

#[derive(Debug, Clone, Copy)]
pub struct Watch<'a> {
    pub root: &'a Path,
    pub folder: &'a str,
    pub skip: &'a [String],
    pub outputs: &'a [String],
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outputs {
    pub files: BTreeMap<String, Stamp>,
    pub removed: Vec<String>,
    pub changed_inputs: Vec<String>,
}

impl Snapshot {
    #[must_use]
    pub(crate) fn stamp(&self, path: &str) -> Option<Stamp> {
        self.files.get(path).map(|seen| seen.stamp)
    }
}

pub(crate) fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = fs::symlink_metadata(path).ok()?;
    Some(Stamp {
        len: metadata.len(),
        modified: metadata
            .modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos(),
    })
}

pub fn snapshot(watch: Watch<'_>) -> Result<Snapshot, Error> {
    let kept = walk(watch, false)?;
    let mut files = BTreeMap::new();
    for path in walk(watch, true)? {
        if let Some(stamp) = stamp(&watch.root.join(&path)) {
            let ignored = kept.binary_search(&path).is_err();
            files.insert(path, Seen { stamp, ignored });
        }
    }
    Ok(Snapshot { files })
}

fn walk(watch: Watch<'_>, everything: bool) -> Result<Vec<String>, Error> {
    let start = if watch.folder == "." {
        watch.root.to_path_buf()
    } else {
        watch.root.join(watch.folder)
    };
    let skipped: Vec<PathBuf> = watch
        .skip
        .iter()
        .map(|path| watch.root.join(path))
        .collect();
    let made: Vec<PathBuf> = watch
        .outputs
        .iter()
        .filter(|glob| !glob.starts_with('!'))
        .map(|glob| folder_of(glob))
        .filter(|folder| !folder.is_empty())
        .map(|folder| start.join(folder))
        .collect();
    let mut builder = ignore::WalkBuilder::new(&start);
    if everything {
        builder.standard_filters(false);
    } else {
        builder.hidden(false).ignore(false).require_git(false);
    }
    let walk = builder
        .filter_entry(move |entry| {
            (!axle_paths::skipped(entry.file_name())
                || made_inside(entry.file_name(), entry.path(), &made))
                && !skipped.iter().any(|skip| entry.path() == skip)
        })
        .build();
    let mut found = Vec::new();
    for entry in walk {
        let entry = entry.map_err(|error| Error::Read {
            file: watch.folder.to_owned(),
            reason: error.to_string(),
        })?;
        if entry.file_type().is_some_and(|kind| !kind.is_dir()) {
            let relative = entry
                .path()
                .strip_prefix(watch.root)
                .unwrap_or_else(|_| entry.path());
            found.push(RelativePath::new(relative).as_str().to_owned());
        }
    }
    found.sort();
    Ok(found)
}

fn folder_of(glob: &str) -> String {
    let parts: Vec<&str> = glob.split('/').collect();
    parts[..parts.len().saturating_sub(1)]
        .iter()
        .copied()
        .take_while(|part| !axle_globwalk::is_glob(part) && *part != "..")
        .collect::<Vec<_>>()
        .join("/")
}

fn made_inside(name: &std::ffi::OsStr, path: &Path, made: &[PathBuf]) -> bool {
    axle_paths::installed(name) && made.iter().any(|folder| path.starts_with(folder))
}

pub fn outputs(
    folder: &str,
    declared: Option<&[&str]>,
    inputs: &BTreeSet<String>,
    before: &Snapshot,
    after: &Snapshot,
) -> Result<Outputs, Error> {
    let changed: Vec<&str> = after
        .files
        .iter()
        .filter(|(path, seen)| before.files.get(*path).map(|old| old.stamp) != Some(seen.stamp))
        .map(|(path, _)| path.as_str())
        .collect();
    let gone: Vec<&str> = before
        .files
        .keys()
        .filter(|path| !after.files.contains_key(*path))
        .map(String::as_str)
        .collect();
    let made = declared
        .map(|globs| Matcher::new(globs.iter().copied()))
        .transpose()
        .map_err(|error| Error::Read {
            file: declared.unwrap_or_default().join(", "),
            reason: error.to_string(),
        })?;
    let is_input = |path: &str| {
        inputs.contains(path)
            || (after.files.get(path).is_some_and(|seen| !seen.ignored)
                && !made
                    .as_ref()
                    .is_some_and(|made| made.matches(&local(folder, path))))
    };
    let changed_inputs: Vec<String> = changed
        .iter()
        .chain(&gone)
        .filter(|path| is_input(path))
        .map(|path| (*path).to_owned())
        .collect();
    let (files, removed) = match declared {
        Some(globs) => declared_outputs(folder, globs, after, &gone)?,
        None => found_outputs(folder, &is_input, after, &changed, &gone),
    };
    Ok(Outputs {
        files: files
            .into_iter()
            .filter_map(|path| after.stamp(path).map(|stamp| (path.to_owned(), stamp)))
            .collect(),
        removed: removed.into_iter().map(str::to_owned).collect(),
        changed_inputs,
    })
}

type Paths<'a> = (Vec<&'a str>, Vec<&'a str>);

fn local(folder: &str, path: &str) -> String {
    axle_paths::inside(path, folder).unwrap_or(path).to_owned()
}

fn declared_outputs<'a>(
    folder: &str,
    globs: &[&str],
    after: &'a Snapshot,
    gone: &[&'a str],
) -> Result<Paths<'a>, Error> {
    let wanted = Matcher::new(globs.iter().copied()).map_err(|error| Error::Read {
        file: globs.join(", "),
        reason: error.to_string(),
    })?;
    let matches = |path: &str| wanted.matches(&local(folder, path));
    Ok((
        after
            .files
            .keys()
            .map(String::as_str)
            .filter(|path| matches(path))
            .collect(),
        gone.iter().copied().filter(|path| matches(path)).collect(),
    ))
}

fn found_outputs<'a>(
    folder: &str,
    is_input: &impl Fn(&str) -> bool,
    after: &'a Snapshot,
    changed: &[&'a str],
    gone: &[&'a str],
) -> Paths<'a> {
    let output = |path: &str| !is_input(path) && !is_env_file(path);
    let touched: BTreeSet<String> = changed
        .iter()
        .chain(gone)
        .filter(|path| output(path))
        .map(|path| top(&local(folder, path)))
        .collect();
    let within = |path: &str| touched.contains(&top(&local(folder, path)));
    (
        after
            .files
            .iter()
            .filter(|(path, seen)| seen.ignored && output(path) && within(path))
            .map(|(path, _)| path.as_str())
            .collect(),
        gone.iter().copied().filter(|path| output(path)).collect(),
    )
}

fn top(path: &str) -> String {
    path.split('/').next().unwrap_or(path).to_owned()
}

fn is_env_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name == ".env" || name.starts_with(".env.")
}
