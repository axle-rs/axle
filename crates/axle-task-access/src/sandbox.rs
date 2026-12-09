use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use tempfile::TempDir;

const INSTALLED: [&str; 2] = ["node_modules", ".yarn"];
const KEPT_HIDDEN: [&str; 2] = [".bin", ".pnpm"];

#[derive(Debug)]
pub struct Sandbox {
    folder: TempDir,
    real: PathBuf,
    canonical: PathBuf,
}

impl Sandbox {
    pub fn new(real: &Path, files: &BTreeSet<String>) -> io::Result<Self> {
        let temporary = env::temp_dir();
        let temporary = if cfg!(windows) {
            temporary
        } else {
            fs::canonicalize(temporary)?
        };
        let sandbox = Self {
            folder: tempfile::Builder::new()
                .prefix("axle-check-")
                .tempdir_in(temporary)?,
            real: real.to_path_buf(),
            canonical: fs::canonicalize(real)?,
        };
        let mut folders = BTreeSet::from([PathBuf::new()]);
        for file in files {
            let path = Path::new(file);
            if sandbox.copy(path)? {
                folders.extend(path.ancestors().skip(1).map(Path::to_path_buf));
            }
        }
        for folder in &folders {
            for name in INSTALLED {
                let from = sandbox.real.join(folder).join(name);
                if from.is_dir() {
                    sandbox.mirror(&from, &sandbox.root().join(folder).join(name))?;
                }
            }
        }
        Ok(sandbox)
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        self.folder.path()
    }

    #[must_use]
    pub fn same(&self, file: &str) -> bool {
        match (
            fs::read(self.real.join(file)),
            fs::read(self.root().join(file)),
        ) {
            (Ok(real), Ok(made)) => real == self.as_if_real(&made),
            _ => false,
        }
    }

    fn as_if_real(&self, made: &[u8]) -> Vec<u8> {
        let real = self.real.to_string_lossy();
        let root = self.root().to_string_lossy();
        let forward = |path: &str| path.replace('\\', "/");
        let native = replaced(made, root.as_bytes(), real.as_bytes());
        replaced(
            &native,
            forward(&root).as_bytes(),
            forward(&real).as_bytes(),
        )
    }

    fn copy(&self, path: &Path) -> io::Result<bool> {
        let from = self.real.join(path);
        if !path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
            || !fs::metadata(&from).is_ok_and(|found| found.is_file())
        {
            return Ok(false);
        }
        let to = self.root().join(path);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&from, &to)?;
        Ok(true)
    }

    fn mirror(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let name = entry.file_name();
            let text = name.to_string_lossy();
            let (from, at) = (entry.path(), to.join(&name));
            let Ok(found) = fs::metadata(&from) else {
                continue;
            };
            if found.is_file() {
                if !at.exists() {
                    fs::copy(&from, &at)?;
                }
                continue;
            }
            let hidden = text.starts_with('.') && !KEPT_HIDDEN.contains(&text.as_ref());
            if !found.is_dir() || hidden {
                continue;
            }
            if at.is_dir() || (text.starts_with('@') && !entry.file_type()?.is_symlink()) {
                self.mirror(&from, &at)?;
            } else {
                link(&self.target(&from)?, &at)?;
            }
        }
        Ok(())
    }

    fn target(&self, from: &Path) -> io::Result<PathBuf> {
        let found = fs::canonicalize(from)?;
        match found.strip_prefix(&self.canonical) {
            Ok(inside)
                if !inside
                    .components()
                    .any(|part| INSTALLED.iter().any(|name| part.as_os_str() == *name)) =>
            {
                let at = self.root().join(inside);
                fs::create_dir_all(&at)?;
                Ok(at)
            }
            _ => Ok(found),
        }
    }
}

fn replaced(text: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    if from.is_empty() {
        return text.to_vec();
    }
    let mut result = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.windows(from.len()).position(|part| part == from) {
        result.extend_from_slice(&rest[..at]);
        result.extend_from_slice(to);
        rest = &rest[at + from.len()..];
    }
    result.extend_from_slice(rest);
    result
}

#[cfg(windows)]
fn link(target: &Path, at: &Path) -> io::Result<()> {
    junction::create(target, at)
}

#[cfg(unix)]
fn link(target: &Path, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(test)]
mod tests {
    use super::replaced;

    #[test]
    fn replaces_every_occurrence_of_a_path() {
        assert_eq!(
            replaced(b"/tmp/a/x and /tmp/a/y", b"/tmp/a", b"/repo"),
            b"/repo/x and /repo/y"
        );
        assert_eq!(
            replaced(b"nothing here", b"/tmp/a", b"/repo"),
            b"nothing here"
        );
    }
}
