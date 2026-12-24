use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use similar::TextDiff;

use crate::failed::Failed;

const STAGED: &str = ".axle-new";
pub(crate) const CONFIG: &str = "axle.toml";
pub(crate) const MANIFEST: &str = "package.json";
pub(crate) const PNPM_WORKSPACE: &str = "pnpm-workspace.yaml";
pub(crate) const GITIGNORE: &str = ".gitignore";
pub(crate) const APPS: &str = "apps";
pub(crate) const PACKAGES: &str = "packages";
pub(crate) const DEPENDENCY_FIELDS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub file: String,
    pub before: Option<String>,
    pub after: String,
}

impl Change {
    #[must_use]
    pub fn diff(&self) -> String {
        let old = if self.before.is_some() {
            format!("a/{}", self.file)
        } else {
            "/dev/null".to_owned()
        };
        TextDiff::from_lines(self.before.as_deref().unwrap_or_default(), &self.after)
            .unified_diff()
            .header(&old, &format!("b/{}", self.file))
            .to_string()
    }
}

pub fn write(root: &Path, changes: &[Change]) -> Result<(), Failed> {
    if let Some(change) = changes.iter().find(|change| !contained(root, &change.file)) {
        return Err(outside(&change.file));
    }
    let mut staged = Vec::new();
    for change in changes {
        let path = root.join(&change.file);
        let temporary = staged_path(&path);
        let written = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&temporary, &change.after));
        if let Err(error) = written {
            discard(&staged);
            let _ = fs::remove_file(&temporary);
            return Err(not_written(&change.file, &error));
        }
        staged.push(temporary);
    }
    for (done, (change, temporary)) in changes.iter().zip(&staged).enumerate() {
        if let Err(error) = fs::rename(temporary, root.join(&change.file)) {
            restore(root, &changes[..done]);
            discard(&staged[done..]);
            return Err(not_written(&change.file, &error));
        }
    }
    Ok(())
}

fn contained(root: &Path, file: &str) -> bool {
    let Ok(root) = fs::canonicalize(root) else {
        return false;
    };
    let mut existing = root.join(file);
    while existing.symlink_metadata().is_err() {
        if !existing.pop() {
            return false;
        }
    }
    fs::canonicalize(&existing)
        .is_ok_and(|found| found.starts_with(&root) && !found.starts_with(root.join(".git")))
}

fn outside(file: &str) -> Failed {
    Failed::new(
        "file-not-written",
        &format!("couldn't write {file}: a link takes it outside the repository or into .git"),
        "Remove the link, or write somewhere else. Nothing was changed.",
    )
}

fn staged_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(STAGED);
    path.with_file_name(name)
}

fn discard(staged: &[PathBuf]) {
    for temporary in staged {
        let _ = fs::remove_file(temporary);
    }
}

fn restore(root: &Path, changes: &[Change]) {
    for change in changes {
        let path = root.join(&change.file);
        let _ = match &change.before {
            Some(before) => fs::write(&path, before),
            None => fs::remove_file(&path),
        };
    }
}

pub(crate) fn not_written(file: &str, error: &io::Error) -> Failed {
    Failed::new(
        "file-not-written",
        &format!("couldn't write {file}: {error}"),
        "Check that the file isn't open elsewhere and that you can write to its folder. Nothing was changed.",
    )
}

pub(crate) fn not_written_by(path: &Path, error: &io::Error, command: &str) -> Failed {
    Failed::new(
        "file-not-written",
        &format!("couldn't write {}: {error}", path.display()),
        format!("Check that the folder can be written to, then run {command} again."),
    )
}

pub(crate) fn mistaken(file: &str, reason: &str, command: &str) -> Failed {
    Failed::new(
        "file-has-a-mistake",
        &format!("{file} has a mistake: {reason}"),
        format!("Fix {file}, then run {command} again."),
    )
}

pub fn copy_folder(from: &Path, to: &Path, skipped: &[&str], command: &str) -> Result<(), Failed> {
    let not_copied = |path: &Path, error: &io::Error| not_written_by(path, error, command);
    let entries = fs::read_dir(from)
        .map_err(|error| unreadable(&from.display().to_string(), &error, command))?;
    fs::create_dir_all(to).map_err(|error| not_copied(to, &error))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if skipped.contains(&name.to_string_lossy().as_ref()) {
            continue;
        }
        let (source, target) = (entry.path(), to.join(&name));
        if source.is_dir() {
            copy_folder(&source, &target, skipped, command)?;
        } else {
            fs::copy(&source, &target).map_err(|error| not_copied(&target, &error))?;
        }
    }
    Ok(())
}

pub(crate) fn config(root: &Path) -> Result<(Option<String>, toml_edit::DocumentMut), Failed> {
    let before = match fs::read_to_string(root.join(CONFIG)) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            return Err(Failed::new(
                "could-not-read",
                &format!("couldn't read {CONFIG}: {error}"),
                "Check that axle.toml can be read, then run axle again.",
            ));
        }
    };
    let document = before
        .as_deref()
        .unwrap_or_default()
        .parse()
        .map_err(|error: toml_edit::TomlError| mistake(error.message()))?;
    Ok((before, document))
}

pub(crate) fn rendered(document: &toml_edit::DocumentMut) -> String {
    let text = document.to_string();
    let lines: Vec<&str> = text.lines().collect();
    match lines.iter().position(|line| line.starts_with("#:schema")) {
        None | Some(0) => text,
        Some(schema) => {
            let rest: Vec<&str> = lines
                .iter()
                .enumerate()
                .filter(|(number, _)| *number != schema)
                .map(|(_, line)| *line)
                .collect();
            let rest = rest.join("\n");
            let rest = rest.trim();
            if rest.is_empty() {
                format!("{}\n", lines[schema])
            } else {
                format!("{}\n\n{rest}\n", lines[schema])
            }
        }
    }
}

pub(crate) fn table<'a>(
    parent: &'a mut toml_edit::Table,
    key: &str,
    shown: &str,
) -> Result<&'a mut toml_edit::Table, Failed> {
    parent
        .entry(key)
        .or_insert_with(|| {
            let mut table = toml_edit::Table::new();
            table.set_implicit(true);
            toml_edit::Item::Table(table)
        })
        .as_table_mut()
        .ok_or_else(|| mistake(&format!("{shown} has to be a table")))
}

fn mistake(reason: &str) -> Failed {
    Failed::new(
        "file-has-a-mistake",
        &format!("{CONFIG} has a mistake: {reason}"),
        "Fix that line of axle.toml, then run axle again.",
    )
}

pub(crate) fn read(root: &Path, file: &str, command: &str) -> Result<Option<String>, Failed> {
    match fs::read_to_string(root.join(file)) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(unreadable(file, &error, command)),
    }
}

pub(crate) fn unreadable(file: &str, error: &io::Error, command: &str) -> Failed {
    Failed::new(
        "could-not-read",
        &format!("couldn't read {file}: {error}"),
        format!("Check that {file} can be read, then run {command} again."),
    )
}

pub(crate) fn normalized(folder: &str, path: &str) -> Option<String> {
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

pub(crate) fn joined(folder: &str, file: &str) -> String {
    if folder.is_empty() {
        file.to_owned()
    } else {
        format!("{folder}/{file}")
    }
}

pub(crate) fn files_under(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if let Ok(inside) = path.strip_prefix(root) {
                files.push(
                    inside
                        .components()
                        .map(|part| part.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
    }
    files.sort();
    files
}
