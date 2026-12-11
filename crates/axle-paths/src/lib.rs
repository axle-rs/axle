use std::cmp::Ordering;
use std::ffi::OsStr;
use std::fmt;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

const ROOT: &str = ".";
const INSTALLED: &str = "node_modules";
const SKIPPED: [&str; 3] = [".git", ".axle", INSTALLED];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct RelativePath(String);

impl RelativePath {
    #[must_use]
    pub fn root() -> Self {
        Self(ROOT.to_owned())
    }

    #[must_use]
    pub fn new(path: &Path) -> Self {
        let parts: Vec<_> = path
            .components()
            .filter_map(|component| match component {
                Component::Normal(part) => Some(part.to_string_lossy()),
                _ => None,
            })
            .collect();
        if parts.is_empty() {
            Self::root()
        } else {
            Self(parts.join("/"))
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn join(&self, file: &str) -> String {
        if self.0 == ROOT {
            file.to_owned()
        } else {
            format!("{}/{file}", self.0)
        }
    }
}

impl Ord for RelativePath {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.split('/').cmp(other.0.split('/'))
    }
}

impl PartialOrd for RelativePath {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for RelativePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[must_use]
pub fn skipped(name: &OsStr) -> bool {
    SKIPPED.iter().any(|skip| named(name, skip))
}

#[must_use]
pub fn installed(name: &OsStr) -> bool {
    named(name, INSTALLED)
}

fn named(name: &OsStr, wanted: &str) -> bool {
    if cfg!(windows) {
        name.eq_ignore_ascii_case(wanted)
    } else {
        name == wanted
    }
}

#[must_use]
pub fn may_open_git(name: &str) -> bool {
    name.trim_end_matches(['.', ' '])
        .eq_ignore_ascii_case(".git")
        || (cfg!(windows)
            && (name.contains(':')
                || name.char_indices().any(|(at, character)| {
                    character == '~'
                        && name[at + 1..].starts_with(|next: char| next.is_ascii_digit())
                })))
}

#[must_use]
pub fn prefix(folder: &str) -> &str {
    if folder == ROOT { "" } else { folder }
}

#[must_use]
pub fn inside<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    match prefix(folder) {
        "" => Some(path),
        folder => path.strip_prefix(folder)?.strip_prefix('/'),
    }
}

#[must_use]
pub fn seen_from(path: &str, folder: &str) -> String {
    let folder: Vec<&str> = prefix(folder)
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let path: Vec<&str> = path.split('/').collect();
    let shared = folder
        .iter()
        .zip(&path)
        .take_while(|(left, right)| left == right)
        .count();
    let mut parts = vec![".."; folder.len() - shared];
    parts.extend(&path[shared..]);
    parts.join("/")
}

pub fn absolute(path: &Path) -> io::Result<PathBuf> {
    let mut resolved = PathBuf::new();
    for component in std::path::absolute(path)?.components() {
        match component {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::CurDir => {}
            other => resolved.push(other),
        }
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{RelativePath, absolute, inside, may_open_git, prefix, seen_from};

    #[test]
    fn resolves_parent_folders_in_an_absolute_path() {
        let base = std::env::temp_dir();
        let resolved =
            absolute(&base.join("a").join("..").join("b").join(".")).expect("the path resolves");
        assert_eq!(resolved, base.join("b"));
    }

    #[test]
    fn joins_folders_with_a_forward_slash() {
        let path = RelativePath::new(&Path::new("apps").join("web"));
        assert_eq!(path.as_str(), "apps/web");
        assert_eq!(path.join("package.json"), "apps/web/package.json");
    }

    #[test]
    fn leaves_out_dots_and_roots() {
        assert_eq!(
            RelativePath::new(Path::new("./apps/web")).as_str(),
            "apps/web"
        );
    }

    #[test]
    fn calls_the_root_a_dot() {
        let root = RelativePath::new(Path::new(""));
        assert_eq!(root.as_str(), ".");
        assert_eq!(root.join("package.json"), "package.json");
    }

    #[test]
    fn finds_paths_inside_a_folder() {
        assert_eq!(prefix("."), "");
        assert_eq!(prefix("apps/web"), "apps/web");
        assert_eq!(inside("apps/web/src/a.ts", "apps/web"), Some("src/a.ts"));
        assert_eq!(inside("apps/webby/a.ts", "apps/web"), None);
        assert_eq!(inside("apps/web", "apps/web"), None);
        assert_eq!(inside("a.ts", "."), Some("a.ts"));
    }

    #[test]
    fn writes_a_path_as_seen_from_a_folder() {
        assert_eq!(seen_from("apps/web/src/a.ts", "apps/web"), "src/a.ts");
        assert_eq!(
            seen_from("packages/ui/src/b.ts", "apps/web"),
            "../../packages/ui/src/b.ts"
        );
        assert_eq!(seen_from("apps/webby/a.ts", "apps/web"), "../webby/a.ts");
        assert_eq!(seen_from("a.ts", "."), "a.ts");
    }

    #[test]
    fn orders_folder_by_folder() {
        let dash = RelativePath::new(Path::new("packages/a-b"));
        let nested = RelativePath::new(Path::new("packages/a/b"));
        assert!(nested < dash);
    }

    #[test]
    fn knows_the_names_that_open_the_git_folder() {
        for name in [".git", ".GIT", ".git.", ".git ", ".git. ."] {
            assert!(may_open_git(name), "{name}");
        }
        for name in ["git", ".github", ".gitignore", "a~b"] {
            assert!(!may_open_git(name), "{name}");
        }
        assert_eq!(may_open_git("GIT~1"), cfg!(windows));
        assert_eq!(may_open_git(".git::$INDEX_ALLOCATION"), cfg!(windows));
    }
}
