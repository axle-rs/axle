use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

use axle_hash::Hash;
use axle_run::Notice;

use crate::http::READ_ONLY;
use crate::wrap::Keys;
use crate::{Mode, Removed, old, unique};

const QUEUED: usize = 16;
pub const ENTRY: &str = "axle";
pub const DEFAULT_TEAM: &str = "default";
pub const PART: &str = "part";

#[must_use]
pub fn entry_path(root: &Path, team: &str, hash: &Hash) -> PathBuf {
    root.join(team)
        .join(&hash.as_str()[..2])
        .join(format!("{hash}.{ENTRY}"))
}

pub fn write_entry(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(folder)?;
    let temporary = folder.join(format!("{}.{PART}", unique()));
    let written = fs::write(&temporary, bytes).and_then(|()| crate::replaced(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

pub fn clean_folder(folder: &Path, older_than: Option<Duration>) -> io::Result<Removed> {
    let now = SystemTime::now();
    let mut removed = Removed::default();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == ENTRY)
                && old(metadata.modified().ok(), older_than, now)
                && fs::remove_file(&path).is_ok()
            {
                removed.entries += 1;
                removed.bytes += metadata.len();
            }
        }
    }
    Ok(removed)
}

#[must_use]
pub fn valid_team(team: &str) -> bool {
    (1..=64).contains(&team.len())
        && !team.starts_with('.')
        && !team.ends_with('.')
        && team.chars().all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || "-_.".contains(character)
        })
        && !device(team.split('.').next().unwrap_or(team))
}

fn device(name: &str) -> bool {
    matches!(name, "con" | "prn" | "aux" | "nul")
        || matches!(
            name.as_bytes(),
            [b'c', b'o', b'm', b'0'..=b'9'] | [b'l', b'p', b't', b'0'..=b'9']
        )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Unreachable(String),
    Entry(String),
    Rejected(String),
    ReadOnly,
}

pub trait Store: Send + Sync + fmt::Debug {
    fn get(&self, hash: &Hash) -> Result<Option<Vec<u8>>, Failure>;

    fn put(&self, hash: &Hash, bytes: &[u8]) -> Result<(), Failure>;

    fn clean(&self, older_than: Option<Duration>) -> Result<Removed, Failure>;
}

#[derive(Debug)]
pub struct Folder {
    root: PathBuf,
    team: String,
    timeout: Duration,
}

impl Folder {
    #[must_use]
    pub fn new(root: &Path, team: &str, timeout: Duration) -> Self {
        Self {
            root: root.to_path_buf(),
            team: team.to_owned(),
            timeout,
        }
    }

    fn within<T: Send + 'static>(
        &self,
        hash: &Hash,
        work: impl FnOnce(&Path) -> io::Result<T> + Send + 'static,
    ) -> Result<T, Failure> {
        let (root, path) = (self.root.clone(), entry_path(&self.root, &self.team, hash));
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let done = if root.is_dir() {
                work(&path).map_err(|error| Failure::Unreachable(error.to_string()))
            } else {
                Err(Failure::Unreachable(format!(
                    "the folder {} doesn't exist",
                    root.display()
                )))
            };
            let _ = sender.send(done);
        });
        receiver
            .recv_timeout(self.timeout)
            .unwrap_or_else(|_| Err(timed_out(self.timeout)))
    }
}

pub(crate) fn timed_out(timeout: Duration) -> Failure {
    Failure::Unreachable(format!("it gave no answer for {}s", timeout.as_secs()))
}

impl Store for Folder {
    fn get(&self, hash: &Hash) -> Result<Option<Vec<u8>>, Failure> {
        self.within(hash, |path| match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        })
    }

    fn put(&self, hash: &Hash, bytes: &[u8]) -> Result<(), Failure> {
        let bytes = bytes.to_vec();
        self.within(hash, move |path| write_entry(path, &bytes))
    }

    fn clean(&self, older_than: Option<Duration>) -> Result<Removed, Failure> {
        if !self.root.is_dir() {
            return Err(Failure::Unreachable(format!(
                "the folder {} doesn't exist",
                self.root.display()
            )));
        }
        clean_folder(&self.root.join(&self.team), older_than)
            .map_err(|error| Failure::Unreachable(error.to_string()))
    }
}

#[derive(Debug, Default)]
struct Shared {
    off: AtomicBool,
    read_only: AtomicBool,
    waiting: AtomicUsize,
    warnings: Mutex<Vec<Notice>>,
}

impl Shared {
    fn failed(&self, failure: Failure) -> Option<Notice> {
        match failure {
            Failure::Unreachable(reason) => (!self.off.swap(true, Ordering::Relaxed)).then(|| {
                Notice::new(
                    "remote-cache-unreachable",
                    &format!(
                        "Axle couldn't use the remote cache, so this run goes on without it: {reason}"
                    ),
                    "Check the url under [cache.remote] in axle.toml, the network and the token, or give a slow network a longer timeout there. The local cache still works.",
                )
            }),
            Failure::Entry(reason) => Some(entry_refused(&reason)),
            Failure::Rejected(reason) => Some(Notice::new(
                "remote-cache-upload-rejected",
                &format!("the remote cache didn't take an entry: {reason}"),
                "Raise the server's limit, such as AXLE_SERVER_MAX_ENTRY for axle-server, or declare outputs that leave large files out.",
            )),
            Failure::ReadOnly => (!self.read_only.swap(true, Ordering::Relaxed)).then(|| {
                Notice::new(
                    "remote-cache-read-only",
                    &"the token may only read from the remote cache, so this run uploads nothing",
                    "Use --cache local:rw,remote:r with this token, or ask for a token that may write.",
                )
            }),
        }
    }

    fn warn(&self, notice: Notice) {
        self.warnings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(notice);
    }
}

#[must_use]
pub fn entry_refused(reason: &str) -> Notice {
    Notice::new(
        "remote-cache-entry-refused",
        &format!("Axle refused an entry of the remote cache: {reason}"),
        "Check that every machine uses the same keys under [cache.remote]. If they do, someone may have changed the entry.",
    )
}

#[derive(Debug)]
struct Uploads {
    queue: SyncSender<(Hash, Vec<u8>)>,
    done: Receiver<()>,
}

#[derive(Debug)]
pub struct Remote {
    store: Arc<dyn Store>,
    keys: Arc<Keys>,
    mode: Mode,
    shared: Arc<Shared>,
    uploads: Mutex<Option<Uploads>>,
}

impl Remote {
    #[must_use]
    pub fn new(store: Arc<dyn Store>, keys: Keys, mode: Mode) -> Self {
        Self {
            store,
            keys: Arc::new(keys),
            mode,
            shared: Arc::default(),
            uploads: Mutex::new(None),
        }
    }

    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    fn on(&self) -> bool {
        !self.shared.off.load(Ordering::Relaxed)
    }

    pub fn get(&self, hash: &Hash) -> Result<Option<Vec<u8>>, Option<Notice>> {
        if !self.mode.read || !self.on() {
            return Ok(None);
        }
        match self.store.get(hash) {
            Ok(None) => Ok(None),
            Ok(Some(bytes)) => self
                .keys
                .open(hash, &bytes)
                .map(Some)
                .map_err(|reason| Some(entry_refused(&reason))),
            Err(failure) => Err(self.shared.failed(failure)),
        }
    }

    pub fn upload(&self, hash: &Hash, entry: Vec<u8>) -> bool {
        if !self.mode.write || !self.on() || self.shared.read_only.load(Ordering::Relaxed) {
            return false;
        }
        let queue = self
            .uploads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(|| self.uploader())
            .queue
            .clone();
        self.shared.waiting.fetch_add(1, Ordering::Relaxed);
        let queued = queue.send((hash.clone(), entry)).is_ok();
        if !queued {
            self.shared.waiting.fetch_sub(1, Ordering::Relaxed);
        }
        queued
    }

    fn uploader(&self) -> Uploads {
        let (queue, queued) = mpsc::sync_channel::<(Hash, Vec<u8>)>(QUEUED);
        let (finished, done) = mpsc::channel();
        let (store, keys, shared) = (
            Arc::clone(&self.store),
            Arc::clone(&self.keys),
            Arc::clone(&self.shared),
        );
        thread::spawn(move || {
            for (hash, entry) in queued {
                if !shared.off.load(Ordering::Relaxed) && !shared.read_only.load(Ordering::Relaxed)
                {
                    let put = keys
                        .seal(&hash, &entry)
                        .map_err(Failure::Entry)
                        .and_then(|sealed| store.put(&hash, &sealed));
                    if let Err(failure) = put
                        && let Some(notice) = shared.failed(failure)
                    {
                        shared.warn(notice);
                    }
                }
                shared.waiting.fetch_sub(1, Ordering::Relaxed);
            }
            let _ = finished.send(());
        });
        Uploads { queue, done }
    }

    pub fn finish(&self, patience: Duration) -> Vec<Notice> {
        let uploads = self
            .uploads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(Uploads { queue, done }) = uploads {
            drop(queue);
            if done.recv_timeout(patience).is_err() {
                let left = self.shared.waiting.load(Ordering::Relaxed);
                self.shared.warn(Notice::new(
                    "remote-cache-upload-unfinished",
                    &format!(
                        "{left} {} to the remote cache didn't finish within {} seconds",
                        if left == 1 { "upload" } else { "uploads" },
                        patience.as_secs()
                    ),
                    "Check the network's speed to the remote cache. The tasks themselves ran; only these uploads were given up.",
                ));
            }
        }
        std::mem::take(
            &mut *self
                .shared
                .warnings
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(reason) | Self::Entry(reason) | Self::Rejected(reason) => {
                f.write_str(reason)
            }
            Self::ReadOnly => f.write_str(READ_ONLY),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axle_hash::Hash;

    use super::{Failure, Folder};

    #[test]
    fn gives_up_on_a_folder_that_hangs() {
        let folder = Folder::new(&std::env::temp_dir(), "web", Duration::from_millis(50));
        let hash = Hash::parse(&"a".repeat(64)).expect("a valid hash");
        let hung = folder.within(&hash, |_| {
            std::thread::sleep(Duration::from_secs(2));
            Ok(())
        });
        assert!(
            matches!(hung, Err(Failure::Unreachable(reason)) if reason.contains("gave no answer"))
        );
    }
}
