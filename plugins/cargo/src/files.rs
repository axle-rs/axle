use std::fs;
use std::path::Path;
use std::process::Command;

const SKIPPED: [&str; 4] = [".git", ".axle", "node_modules", "target"];

pub(crate) fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

pub(crate) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

pub(crate) fn inside(path: &str, folder: &str) -> bool {
    folder.is_empty() || path == folder || path.starts_with(&format!("{folder}/"))
}

fn wanted(path: &str, name: &str) -> bool {
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop() == Some(name) && !parts.iter().any(|part| SKIPPED.contains(part))
}

fn tracked(root: &Path, name: &str) -> Option<Vec<String>> {
    let listed = Command::new("git")
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ])
        .current_dir(root)
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let mut found: Vec<String> = String::from_utf8_lossy(&listed.stdout)
        .split('\0')
        .filter(|path| wanted(path, name) && root.join(path).is_file())
        .map(str::to_owned)
        .collect();
    found.sort();
    found.dedup();
    Some(found)
}

fn walk(root: &Path, folder: &str, name: &str, found: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(root.join(folder)) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let entry_name = entry.file_name().to_string_lossy().into_owned();
        let path = join(folder, &entry_name);
        match entry.file_type() {
            Ok(kind) if kind.is_dir() && !SKIPPED.contains(&entry_name.as_str()) => {
                walk(root, &path, name, found);
            }
            Ok(kind) if kind.is_file() && entry_name == name => found.push(path),
            _ => {}
        }
    }
}

pub(crate) fn listed(root: &Path, name: &str) -> Vec<String> {
    tracked(root, name).unwrap_or_else(|| {
        let mut found = Vec::new();
        walk(root, "", name, &mut found);
        found
    })
}

#[cfg(test)]
mod tests {
    use super::{inside, join, listed, parent};
    use crate::testing::Repository;

    #[test]
    fn works_with_folders_relative_to_the_root() {
        assert_eq!(join("", "Cargo.toml"), "Cargo.toml");
        assert_eq!(join("crates/a", "Cargo.toml"), "crates/a/Cargo.toml");
        assert_eq!(parent("crates/a"), "crates");
        assert_eq!(parent("crates"), "");
        assert!(inside("crates/a", ""));
        assert!(inside("crates/a", "crates"));
        assert!(!inside("crates-old/a", "crates"));
    }

    #[test]
    fn finds_files_by_name_leaving_out_what_git_ignores() {
        let repository = Repository::new(&[
            (".gitignore", "vendor/\n"),
            ("Cargo.toml", ""),
            ("crates/a/Cargo.toml", ""),
            ("crates/a/target/package/a/Cargo.toml", ""),
            ("vendor/b/Cargo.toml", ""),
            ("web/node_modules/c/Cargo.toml", ""),
        ]);
        let everything = ["Cargo.toml", "crates/a/Cargo.toml", "vendor/b/Cargo.toml"];
        assert_eq!(listed(repository.path(), "Cargo.toml"), everything);
        repository.git(&["init", "--quiet"]);
        assert_eq!(
            listed(repository.path(), "Cargo.toml"),
            ["Cargo.toml", "crates/a/Cargo.toml"]
        );
    }
}
