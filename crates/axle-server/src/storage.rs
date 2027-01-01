use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axle_cache::{ENTRY, PART, Removed, clean_folder, entry_path, valid_team, write_entry};
use axle_hash::Hash;

const TOUCH_AFTER: Duration = Duration::from_hours(1);
const LEFTOVER: Duration = Duration::from_hours(1);

pub trait Storage: Send + Sync + std::fmt::Debug {
    fn get(&self, team: &str, hash: &Hash) -> io::Result<Option<Vec<u8>>>;

    fn exists(&self, team: &str, hash: &Hash) -> io::Result<bool>;

    fn put(&self, team: &str, hash: &Hash, bytes: &[u8]) -> io::Result<()>;

    fn remove(&self, team: &str, hash: &Hash) -> io::Result<()>;

    fn evict(&self, max_age: Duration, max_size: u64) -> io::Result<Evicted>;

    fn clean(&self, team: &str, older_than: Option<Duration>) -> io::Result<Removed>;
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Evicted {
    pub entries: usize,
    pub bytes: u64,
}

#[derive(Debug)]
pub struct Folder {
    root: PathBuf,
}

impl Folder {
    pub fn new(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        Ok(Self {
            root: root.to_path_buf(),
        })
    }

    fn path(&self, team: &str, hash: &Hash) -> PathBuf {
        entry_path(&self.root, team, hash)
    }
}

fn touch(path: &Path) {
    let now = SystemTime::now();
    let stale = fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| now.duration_since(modified).unwrap_or_default() > TOUCH_AFTER);
    if stale && let Ok(file) = File::options().write(true).open(path) {
        let _ = file.set_modified(now);
    }
}

impl Storage for Folder {
    fn get(&self, team: &str, hash: &Hash) -> io::Result<Option<Vec<u8>>> {
        let path = self.path(team, hash);
        match fs::read(&path) {
            Ok(bytes) => {
                touch(&path);
                Ok(Some(bytes))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn exists(&self, team: &str, hash: &Hash) -> io::Result<bool> {
        self.path(team, hash).try_exists()
    }

    fn put(&self, team: &str, hash: &Hash, bytes: &[u8]) -> io::Result<()> {
        write_entry(&self.path(team, hash), bytes)
    }

    fn remove(&self, team: &str, hash: &Hash) -> io::Result<()> {
        match fs::remove_file(self.path(team, hash)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    fn evict(&self, max_age: Duration, max_size: u64) -> io::Result<Evicted> {
        let now = SystemTime::now();
        let mut kept = Vec::new();
        let mut evicted = Evicted::default();
        let remove = |path: &Path, size: u64, evicted: &mut Evicted| {
            if fs::remove_file(path).is_ok() {
                evicted.entries += 1;
                evicted.bytes += size;
            }
        };
        for (path, size, modified) in files(&self.root)? {
            let age = now.duration_since(modified).unwrap_or_default();
            if path.extension().is_some_and(|extension| extension == PART) {
                if age > LEFTOVER {
                    let _ = fs::remove_file(&path);
                }
            } else if age > max_age {
                remove(&path, size, &mut evicted);
            } else {
                kept.push((path, size, modified));
            }
        }
        let mut total: u64 = kept.iter().map(|(_, size, _)| size).sum();
        kept.sort_by_key(|(_, _, modified)| *modified);
        for (path, size, _) in kept {
            if total <= max_size {
                break;
            }
            remove(&path, size, &mut evicted);
            total = total.saturating_sub(size);
        }
        Ok(evicted)
    }

    fn clean(&self, team: &str, older_than: Option<Duration>) -> io::Result<Removed> {
        clean_folder(&self.root.join(team), older_than)
    }
}

fn files(root: &Path) -> io::Result<Vec<(PathBuf, u64, SystemTime)>> {
    let mut found = Vec::new();
    for team in folders(root, valid_team)? {
        for shard in folders(&team, |name| name.len() == 2)? {
            for entry in fs::read_dir(&shard)?.flatten() {
                let path = entry.path();
                let Ok(metadata) = entry.metadata() else {
                    continue;
                };
                if metadata.is_file()
                    && path
                        .extension()
                        .is_some_and(|extension| extension == ENTRY || extension == PART)
                {
                    let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    found.push((path, metadata.len(), modified));
                }
            }
        }
    }
    Ok(found)
}

fn folders(parent: &Path, named: impl Fn(&str) -> bool) -> io::Result<Vec<PathBuf>> {
    Ok(fs::read_dir(parent)?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| entry.file_name().to_str().is_some_and(&named))
        .map(|entry| entry.path())
        .collect())
}

#[derive(Debug)]
pub(crate) struct InBucket {
    bucket: Arc<axle_cache::Bucket>,
}

impl InBucket {
    #[must_use]
    pub(crate) const fn new(bucket: Arc<axle_cache::Bucket>) -> Self {
        Self { bucket }
    }
}

fn failed(failure: &axle_cache::Failure) -> io::Error {
    io::Error::other(failure.to_string())
}

impl Storage for InBucket {
    fn get(&self, team: &str, hash: &Hash) -> io::Result<Option<Vec<u8>>> {
        self.bucket
            .get(team, hash)
            .map_err(|failure| failed(&failure))
    }

    fn exists(&self, team: &str, hash: &Hash) -> io::Result<bool> {
        self.bucket
            .exists(team, hash)
            .map_err(|failure| failed(&failure))
    }

    fn put(&self, team: &str, hash: &Hash, bytes: &[u8]) -> io::Result<()> {
        self.bucket
            .put(team, hash, bytes)
            .map_err(|failure| failed(&failure))
    }

    fn remove(&self, team: &str, hash: &Hash) -> io::Result<()> {
        self.bucket
            .remove(team, hash)
            .map_err(|failure| failed(&failure))
    }

    fn evict(&self, _: Duration, _: u64) -> io::Result<Evicted> {
        Ok(Evicted::default())
    }

    fn clean(&self, team: &str, older_than: Option<Duration>) -> io::Result<Removed> {
        self.bucket
            .clean(team, older_than)
            .map_err(|failure| failed(&failure))
    }
}
