use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Component, Path};

use axle_globwalk::{Matcher, is_glob};
use axle_paths::RelativePath;
use rayon::iter::{
    IndexedParallelIterator, IntoParallelIterator, IntoParallelRefIterator, ParallelIterator,
};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use sha2::Sha256;

use crate::Error;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FileId(String);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Format {
    #[default]
    Sha1,
    Sha256,
}

#[derive(Debug, Default)]
pub struct Files {
    entries: Vec<(RelativePath, FileId)>,
    format: Format,
    untracked: BTreeSet<String>,
}

enum Read {
    File(FileId),
    Missing,
    Folder,
}

enum Found {
    Read(Read),
    Regular { executable: bool },
}

const EXECUTABLE: &str = "+x";

impl FileId {
    fn new(id: String, executable: bool) -> Self {
        if executable {
            Self(format!("{id}{EXECUTABLE}"))
        } else {
            Self(id)
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Reader(Format);

impl Files {
    #[must_use]
    pub fn entries(&self) -> &[(RelativePath, FileId)] {
        &self.entries
    }

    #[must_use]
    pub const fn reader(&self) -> Reader {
        Reader(self.format)
    }

    #[must_use]
    pub fn untracked(&self, path: &str) -> bool {
        self.untracked.contains(path)
    }
}

impl Reader {
    pub fn read(self, root: &Path, path: &str) -> Result<Option<FileId>, Error> {
        match read(root, path, self.0, false)? {
            Read::File(id) => Ok(Some(id)),
            Read::Missing | Read::Folder => Ok(None),
        }
    }
}

pub fn produced(root: &Path, globs: &[String]) -> Result<Vec<String>, Error> {
    let failed = |reason: String| Error::Read {
        file: globs.join(", "),
        reason,
    };
    let matcher = Matcher::new(globs.iter().map(String::as_str))
        .map_err(|error| failed(error.to_string()))?;
    let bases: BTreeSet<String> = globs
        .iter()
        .filter(|glob| !glob.starts_with('!'))
        .map(|glob| base(glob))
        .filter(|base| stays_inside(base))
        .collect();
    let mut found = BTreeSet::new();
    for base in bases {
        let start = root.join(&base);
        if !start.is_dir() {
            continue;
        }
        let package = start.join("package.json").is_file();
        let walk = ignore::WalkBuilder::new(&start)
            .standard_filters(false)
            .filter_entry(move |entry| {
                !axle_paths::skipped(entry.file_name())
                    || (!package && entry.depth() > 0 && axle_paths::installed(entry.file_name()))
            })
            .build();
        for entry in walk {
            let entry = entry.map_err(|error| failed(error.to_string()))?;
            if entry.file_type().is_some_and(|kind| !kind.is_dir()) {
                let relative = entry
                    .path()
                    .strip_prefix(root)
                    .unwrap_or_else(|_| entry.path());
                let path = RelativePath::new(relative).as_str().to_owned();
                if matcher.matches(&path) {
                    found.insert(path);
                }
            }
        }
    }
    Ok(found.into_iter().collect())
}

fn base(glob: &str) -> String {
    let parts: Vec<&str> = glob.split('/').collect();
    parts[..parts.len().saturating_sub(1)]
        .iter()
        .copied()
        .take_while(|part| !is_glob(part))
        .collect::<Vec<_>>()
        .join("/")
}

fn stays_inside(base: &str) -> bool {
    Path::new(base)
        .components()
        .all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}

pub fn files(root: &Path) -> Result<Files, Error> {
    match axle_scm::index(root) {
        Ok(index) => indexed(root, index),
        Err(axle_scm::Error::NotARepository { .. } | axle_scm::Error::GitMissing) => walked(root),
        Err(error) => Err(Error::Git(error)),
    }
}

fn indexed(root: &Path, index: axle_scm::Index) -> Result<Files, Error> {
    let format = match index.files.first() {
        Some(tracked) if tracked.id.len() == 64 => Format::Sha256,
        _ => Format::Sha1,
    };
    let executables: BTreeSet<&RelativePath> = index
        .files
        .iter()
        .filter(|tracked| tracked.executable)
        .map(|tracked| &tracked.path)
        .collect();
    let changed = stored(root, &index.changed, format, |path| {
        executables.contains(path)
    })?;
    let known: BTreeSet<&RelativePath> = index.files.iter().map(|tracked| &tracked.path).collect();
    let untracked: BTreeSet<String> = index
        .changed
        .iter()
        .filter(|path| !known.contains(path))
        .map(|path| path.as_str().to_owned())
        .collect();
    let mut entries: BTreeMap<RelativePath, FileId> = index
        .files
        .into_iter()
        .map(|tracked| (tracked.path, FileId::new(tracked.id, tracked.executable)))
        .collect();
    for path in &index.removed {
        entries.remove(path);
    }
    for (path, found) in index.changed.into_iter().zip(changed) {
        match found {
            Read::File(id) => {
                entries.insert(path, id);
            }
            Read::Missing => {
                entries.remove(&path);
            }
            Read::Folder => {}
        }
    }
    Ok(Files {
        entries: entries.into_iter().collect(),
        format,
        untracked,
    })
}

fn walked(root: &Path) -> Result<Files, Error> {
    let walk = ignore::WalkBuilder::new(root)
        .hidden(false)
        .ignore(false)
        .require_git(false)
        .filter_entry(|entry| !axle_paths::skipped(entry.file_name()))
        .build();
    let mut paths = Vec::new();
    for entry in walk {
        let entry = entry.map_err(|error| Error::Read {
            file: root.display().to_string(),
            reason: error.to_string(),
        })?;
        if entry.file_type().is_some_and(|kind| !kind.is_dir()) {
            let relative = entry
                .path()
                .strip_prefix(root)
                .unwrap_or_else(|_| entry.path());
            paths.push(RelativePath::new(relative));
        }
    }
    paths.sort();
    let found: Vec<Read> = paths
        .par_iter()
        .map(|path| read(root, path.as_str(), Format::Sha1, false))
        .collect::<Result<_, _>>()?;
    Ok(Files {
        entries: paths
            .into_iter()
            .zip(found)
            .filter_map(|(path, found)| match found {
                Read::File(id) => Some((path, id)),
                Read::Missing | Read::Folder => None,
            })
            .collect(),
        format: Format::Sha1,
        untracked: BTreeSet::new(),
    })
}

fn stored(
    root: &Path,
    paths: &[RelativePath],
    format: Format,
    indexed: impl Fn(&RelativePath) -> bool + Sync,
) -> Result<Vec<Read>, Error> {
    let mut found: Vec<Found> = paths
        .par_iter()
        .map(|path| look(root, path.as_str(), format, indexed(path)))
        .collect::<Result<_, _>>()?;
    let regular: Vec<usize> = found
        .iter()
        .enumerate()
        .filter(|(_, found)| matches!(found, Found::Regular { .. }))
        .map(|(position, _)| position)
        .collect();
    let listed: Vec<&str> = regular
        .iter()
        .map(|&position| paths[position].as_str())
        .collect();
    if !listed.is_empty()
        && let Ok(ids) = axle_scm::blobs(root, &listed)
    {
        for (position, id) in regular.into_iter().zip(ids) {
            if let Found::Regular { executable } = found[position] {
                found[position] = Found::Read(Read::File(FileId::new(id, executable)));
            }
        }
    }
    found
        .into_par_iter()
        .zip(paths)
        .map(|(found, path)| match found {
            Found::Read(read) => Ok(read),
            Found::Regular { executable } => content(root, path.as_str(), format, executable),
        })
        .collect()
}

fn read(root: &Path, path: &str, format: Format, indexed: bool) -> Result<Read, Error> {
    match look(root, path, format, indexed)? {
        Found::Read(read) => Ok(read),
        Found::Regular { executable } => content(root, path, format, executable),
    }
}

fn look(root: &Path, path: &str, format: Format, indexed: bool) -> Result<Found, Error> {
    let full = root.join(path);
    let metadata = match fs::symlink_metadata(&full) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(Found::Read(Read::Missing));
        }
        Err(error) => return Err(unreadable(path, &error)),
    };
    if metadata.is_dir() {
        return Ok(Found::Read(Read::Folder));
    }
    if !metadata.is_symlink() {
        return Ok(Found::Regular {
            executable: executable(&metadata, indexed),
        });
    }
    let target = fs::read_link(&full)
        .map_err(|error| unreadable(path, &error))?
        .to_string_lossy()
        .replace('\\', "/")
        .into_bytes();
    let id = blob(format, target.len() as u64, &mut io::Cursor::new(target))
        .map_err(|error| unreadable(path, &error))?;
    Ok(Found::Read(Read::File(FileId::new(id, false))))
}

fn content(root: &Path, path: &str, format: Format, executable: bool) -> Result<Read, Error> {
    match fs::File::open(root.join(path)).and_then(|file| Ok((file.metadata()?.len(), file))) {
        Ok((length, mut file)) => Ok(Read::File(FileId::new(
            blob(format, length, &mut file).map_err(|error| unreadable(path, &error))?,
            executable,
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Read::Missing),
        Err(error) => Err(unreadable(path, &error)),
    }
}

fn unreadable(path: &str, error: &io::Error) -> Error {
    Error::Read {
        file: path.to_owned(),
        reason: error.to_string(),
    }
}

#[cfg(unix)]
fn executable(metadata: &fs::Metadata, _: bool) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o100 != 0
}

#[cfg(not(unix))]
fn executable(_: &fs::Metadata, indexed: bool) -> bool {
    indexed
}

fn blob(format: Format, length: u64, content: &mut dyn io::Read) -> io::Result<String> {
    match format {
        Format::Sha1 => hashed::<Sha1>(length, content),
        Format::Sha256 => hashed::<Sha256>(length, content),
    }
}

fn hashed<D: Digest>(length: u64, content: &mut dyn io::Read) -> io::Result<String> {
    let mut hasher = D::new();
    hasher.update(format!("blob {length}\0"));
    fed(content, length, |bytes| hasher.update(bytes))?;
    Ok(hex(&hasher.finalize()))
}

fn fed(content: &mut dyn io::Read, length: u64, mut update: impl FnMut(&[u8])) -> io::Result<()> {
    let mut buffer = vec![0; 64 * 1024];
    let mut left = length;
    while left > 0 {
        let wanted = usize::try_from(left).map_or(buffer.len(), |left| left.min(buffer.len()));
        let read = content.read(&mut buffer[..wanted])?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        update(&buffer[..read]);
        left -= read as u64;
    }
    Ok(())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}
