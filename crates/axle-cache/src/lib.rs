mod azure;
mod entry;
mod error;
mod http;
mod remote;
mod s3;
mod snapshot;
mod wrap;

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use axle_hash::{Hash, Inputs, digest};
use axle_run::Line;
use serde::{Deserialize, Serialize};

pub use azure::{Azure, Container, SCHEME as AZURE_SCHEME};
pub use entry::{Entry, Meta};
pub use error::Error;
pub use http::{Access, Answer, Http, READ_ONLY, Received, TIMEOUT, identity, tls};
pub use remote::{
    DEFAULT_TEAM, ENTRY, Failure, Folder, PART, Remote, Store, clean_folder, entry_path,
    entry_refused, valid_team, write_entry,
};
pub use s3::{Bucket, S3};
pub use snapshot::{Outputs, Snapshot, Stamp, Watch, outputs, snapshot};
pub use wrap::{KEY_LENGTH, KeyError, Keys};

const FOLDER_VARIABLE: &str = "AXLE_CACHE_DIR";
const DAY: Duration = Duration::from_hours(24);
const TOUCHED: Duration = Duration::from_hours(1);
const ENTRIES: &str = "entries";
const CHECKOUTS: &str = "checkouts";
const TEMPORARY: &str = "temporary";
const EVICTED: &str = "evicted";
const EXTENSION: &str = "tar.zst";
pub const OWN_FILES: [&str; 4] = [ENTRIES, CHECKOUTS, TEMPORARY, EVICTED];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub read: bool,
    pub write: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub age: Duration,
    pub size: u64,
}

#[derive(Debug)]
pub struct Cache {
    folder: PathBuf,
    mode: Mode,
    largest: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct Record {
    hash: Hash,
    outputs: BTreeMap<String, Stamp>,
    removed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub meta: Meta,
    pub at: SystemTime,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Removed {
    pub entries: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub entries: usize,
    pub bytes: u64,
    pub oldest: Option<SystemTime>,
}

#[derive(Debug)]
pub struct Stored<'a> {
    pub inputs: &'a Inputs,
    pub outputs: &'a Outputs,
    pub log: &'a [Line],
    pub duration: Duration,
}

struct Found {
    path: PathBuf,
    size: u64,
    used: SystemTime,
}

impl Mode {
    pub const DEFAULT: Self = Self {
        read: true,
        write: true,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            age: 14 * DAY,
            size: 10_000_000_000,
        }
    }
}

#[must_use]
pub fn folder(variable: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name: &str| variable(name).filter(|value| !value.is_empty());
    if let Some(folder) = set(FOLDER_VARIABLE) {
        return Some(PathBuf::from(folder));
    }
    if cfg!(windows) {
        return set("LOCALAPPDATA").map(|folder| Path::new(&folder).join("axle").join("cache"));
    }
    let home = set("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|home| home.join("Library").join("Caches").join("axle"));
    }
    set("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| home.map(|home| home.join(".cache")))
        .map(|folder| folder.join("axle"))
}

impl Cache {
    pub fn open(folder: &Path, mode: Mode) -> Result<Self, Error> {
        if mode.write {
            for part in [ENTRIES, CHECKOUTS, TEMPORARY] {
                fs::create_dir_all(folder.join(part)).map_err(Error::folder(folder))?;
            }
        }
        Ok(Self {
            folder: folder.to_path_buf(),
            mode,
            largest: Limits::default().size,
        })
    }

    #[must_use]
    pub const fn unpacking_at_most(mut self, bytes: u64) -> Self {
        self.largest = bytes;
        self
    }

    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    fn path(&self, hash: &Hash) -> PathBuf {
        self.folder
            .join(ENTRIES)
            .join(&hash.as_str()[..2])
            .join(format!("{hash}.{EXTENSION}"))
    }

    #[must_use]
    pub fn contains(&self, hash: &Hash) -> bool {
        self.mode.read && self.path(hash).is_file()
    }

    pub fn find(&self, hash: &Hash) -> Result<Option<Entry>, Error> {
        if !self.mode.read {
            return Ok(None);
        }
        let path = self.path(hash);
        let Ok(metadata) = fs::metadata(&path) else {
            return Ok(None);
        };
        if !metadata.is_file() {
            return Ok(None);
        }
        let entry = entry::read(&path, hash, self.largest)?;
        let now = SystemTime::now();
        let used = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if now.duration_since(used).unwrap_or_default() > TOUCHED
            && let Ok(file) = fs::File::options().write(true).open(&path)
        {
            let _ = file.set_modified(now);
        }
        Ok(Some(entry))
    }

    pub fn store(&self, root: &Path, stored: &Stored<'_>) -> Result<(), Error> {
        if !self.mode.write {
            return Ok(());
        }
        let hash = stored.inputs.hash();
        let temporary = self.packed(root, stored)?;
        self.keep(&temporary, &hash)?;
        self.remember(
            root,
            &stored.inputs.task,
            &Record {
                hash,
                outputs: stored.outputs.files.clone(),
                removed: stored.outputs.removed.clone(),
            },
        )
    }

    pub fn pack(&self, root: &Path, stored: &Stored<'_>) -> Result<Vec<u8>, Error> {
        let temporary = self.packed(root, stored)?;
        let bytes = fs::read(&temporary).map_err(Error::folder(&self.folder));
        let _ = fs::remove_file(&temporary);
        bytes
    }

    #[must_use]
    pub fn bytes(&self, hash: &Hash) -> Option<Vec<u8>> {
        fs::read(self.path(hash)).ok()
    }

    pub fn import(&self, root: &Path, hash: &Hash, bytes: &[u8]) -> Result<Entry, Error> {
        let temporary = if self.mode.write {
            self.temporary()?
        } else {
            std::env::temp_dir().join(format!("axle-{}", unique()))
        };
        let restored = fs::File::options()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .and_then(|mut file| file.write_all(bytes))
            .map_err(Error::folder(&self.folder))
            .and_then(|()| entry::read(&temporary, hash, self.largest))
            .and_then(|entry| self.restore_from(&temporary, root, &entry).map(|()| entry));
        match restored {
            Ok(entry) if self.mode.write => self.keep(&temporary, hash).map(|()| entry),
            other => {
                let _ = fs::remove_file(&temporary);
                other
            }
        }
    }

    fn temporary(&self) -> Result<PathBuf, Error> {
        let folder = self.folder.join(TEMPORARY);
        fs::create_dir_all(&folder).map_err(Error::folder(&self.folder))?;
        Ok(folder.join(unique()))
    }

    fn packed(&self, root: &Path, stored: &Stored<'_>) -> Result<PathBuf, Error> {
        let meta = Meta {
            hash: stored.inputs.hash(),
            inputs: stored.inputs.clone(),
            outputs: stored.outputs.files.keys().cloned().collect(),
            removed: stored.outputs.removed.clone(),
            duration_ms: u64::try_from(stored.duration.as_millis()).unwrap_or(u64::MAX),
            created: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
        let temporary = self.temporary()?;
        let written =
            entry::write(&temporary, root, &meta, stored.log).map_err(|error| match error {
                Error::Folder { reason, .. } => Error::Folder {
                    folder: self.folder.clone(),
                    reason,
                },
                error => error,
            });
        discarded_on_error(written, &temporary).map(|()| temporary)
    }

    fn keep(&self, temporary: &Path, hash: &Hash) -> Result<(), Error> {
        let target = self.path(hash);
        let kept = target
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| replaced(temporary, &target))
            .map_err(Error::folder(&self.folder));
        discarded_on_error(kept, temporary)
    }

    pub fn restore(&self, root: &Path, entry: &Entry) -> Result<(), Error> {
        self.restore_from(&self.path(&entry.meta.hash), root, entry)
    }

    fn restore_from(&self, file: &Path, root: &Path, entry: &Entry) -> Result<(), Error> {
        let hash = &entry.meta.hash;
        entry::restore(file, hash, self.largest, root, &entry.meta)?;
        let outputs = entry
            .meta
            .outputs
            .iter()
            .filter_map(|file| snapshot::stamp(&root.join(file)).map(|stamp| (file.clone(), stamp)))
            .collect();
        self.remember(
            root,
            &entry.meta.inputs.task,
            &Record {
                hash: hash.clone(),
                outputs,
                removed: entry.meta.removed.clone(),
            },
        )
    }

    #[must_use]
    pub fn in_place(&self, root: &Path, entry: &Entry) -> bool {
        self.record(root, &entry.meta.inputs.task)
            .is_some_and(|record| {
                record.hash == entry.meta.hash
                    && record.outputs.len() == entry.meta.outputs.len()
                    && record
                        .outputs
                        .iter()
                        .all(|(file, stamp)| snapshot::stamp(&root.join(file)) == Some(*stamp))
                    && record
                        .removed
                        .iter()
                        .all(|file| fs::symlink_metadata(root.join(file)).is_err())
            })
    }

    pub fn remove(&self, hash: &Hash) {
        let _ = fs::remove_file(self.path(hash));
    }

    fn record_path(&self, root: &Path, task: &str) -> PathBuf {
        let checkout = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        self.folder
            .join(CHECKOUTS)
            .join(digest(&checkout.display().to_string()))
            .join(format!("{}.json", digest(task)))
    }

    fn record(&self, root: &Path, task: &str) -> Option<Record> {
        let text = fs::read(self.record_path(root, task)).ok()?;
        serde_json::from_slice(&text)
            .ok()
            .filter(|record: &Record| Hash::parse(record.hash.as_str()).is_some())
    }

    fn remember(&self, root: &Path, task: &str, record: &Record) -> Result<(), Error> {
        if !self.mode.write {
            return Ok(());
        }
        let path = self.record_path(root, task);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(Error::folder(&self.folder))?;
        }
        let temporary = self.folder.join(TEMPORARY).join(unique());
        let text = serde_json::to_vec(record).expect("a record always serializes to JSON");
        let written = fs::write(&temporary, text).and_then(|()| replaced(&temporary, &path));
        discarded_on_error(written, &temporary).map_err(Error::folder(&self.folder))
    }

    #[must_use]
    pub fn last(&self, root: &Path, task: &str) -> Option<Entry> {
        let record = self.record(root, task)?;
        entry::read(&self.path(&record.hash), &record.hash, self.largest).ok()
    }

    #[must_use]
    pub fn last_ran(&self, root: &Path, task: &str) -> Option<Ran> {
        let at = fs::metadata(self.record_path(root, task))
            .and_then(|metadata| metadata.modified())
            .ok()?;
        let record = self.record(root, task)?;
        let meta = entry::read_meta(&self.path(&record.hash), &record.hash, self.largest).ok()?;
        Some(Ran { meta, at })
    }

    fn entries(&self) -> Result<Vec<Found>, Error> {
        let mut found = Vec::new();
        let groups = match fs::read_dir(self.folder.join(ENTRIES)) {
            Ok(groups) => groups,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(found),
            Err(error) => return Err(Error::folder(&self.folder)(error)),
        };
        for group in groups {
            let group = group.map_err(Error::folder(&self.folder))?;
            for file in fs::read_dir(group.path()).map_err(Error::folder(&self.folder))? {
                let file = file.map_err(Error::folder(&self.folder))?;
                let metadata = file.metadata().map_err(Error::folder(&self.folder))?;
                found.push(Found {
                    path: file.path(),
                    size: metadata.len(),
                    used: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                });
            }
        }
        found.sort_by_key(|entry| entry.used);
        Ok(found)
    }

    pub fn status(&self) -> Result<Status, Error> {
        let entries = self.entries()?;
        Ok(Status {
            entries: entries.len(),
            bytes: entries.iter().map(|entry| entry.size).sum(),
            oldest: entries.first().map(|entry| entry.used),
        })
    }

    pub fn clean(&self, older_than: Option<Duration>, now: SystemTime) -> Result<Removed, Error> {
        let mut removed = Removed::default();
        for entry in self.entries()? {
            let old = older_than.is_none_or(|age| unused_for(entry.used, now) >= age);
            if old && fs::remove_file(&entry.path).is_ok() {
                removed.entries += 1;
                removed.bytes += entry.size;
            }
        }
        if older_than.is_none() {
            let _ = fs::remove_dir_all(self.folder.join(CHECKOUTS));
            let _ = fs::remove_dir_all(self.folder.join(TEMPORARY));
        }
        Ok(removed)
    }

    pub fn evict(&self, limits: Limits, now: SystemTime) -> Result<Option<Removed>, Error> {
        if !self.mode.write {
            return Ok(None);
        }
        let marker = self.folder.join(EVICTED);
        let last = fs::metadata(&marker).and_then(|metadata| metadata.modified());
        if last.is_ok_and(|last| unused_for(last, now) < DAY) {
            return Ok(None);
        }
        fs::write(&marker, b"").map_err(Error::folder(&self.folder))?;
        prune(&self.folder.join(TEMPORARY), DAY, now);
        prune(&self.folder.join(CHECKOUTS), limits.age, now);
        let mut removed = self.clean(Some(limits.age), now)?;
        let entries = self.entries()?;
        let mut size: u64 = entries.iter().map(|entry| entry.size).sum();
        for entry in entries {
            if size <= limits.size {
                break;
            }
            if fs::remove_file(&entry.path).is_ok() {
                size -= entry.size;
                removed.entries += 1;
                removed.bytes += entry.size;
            }
        }
        Ok(Some(removed))
    }
}

fn prune(folder: &Path, age: Duration, now: SystemTime) {
    let Ok(items) = fs::read_dir(folder) else {
        return;
    };
    for item in items.flatten() {
        let path = item.path();
        let Ok(metadata) = item.metadata() else {
            continue;
        };
        if metadata.is_dir() {
            prune(&path, age, now);
            let _ = fs::remove_dir(&path);
        } else if metadata
            .modified()
            .is_ok_and(|modified| unused_for(modified, now) >= age)
        {
            let _ = fs::remove_file(&path);
        }
    }
}

fn unused_for(used: SystemTime, now: SystemTime) -> Duration {
    now.duration_since(used).unwrap_or_default()
}

pub(crate) fn old(
    changed: Option<SystemTime>,
    older_than: Option<Duration>,
    now: SystemTime,
) -> bool {
    older_than.is_none_or(|age| changed.is_some_and(|changed| unused_for(changed, now) >= age))
}

pub(crate) fn unique() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(
        "{}-{now}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    )
}

fn discarded_on_error<T, E>(result: Result<T, E>, temporary: &Path) -> Result<T, E> {
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

pub(crate) fn replaced(temporary: &Path, target: &Path) -> io::Result<()> {
    let mut attempts = 0;
    loop {
        match fs::rename(temporary, target) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied && attempts < 5 => {
                attempts += 1;
                std::thread::sleep(Duration::from_millis(20 * attempts));
            }
            Err(_) if target.is_file() => return fs::remove_file(temporary).or(Ok(())),
            Err(error) => return Err(error),
        }
    }
}
