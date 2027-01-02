use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use axle_hash::{Declared, Footprint, Inputs, footprint_key};
use axle_paths::RelativePath;

#[derive(Debug)]
pub struct Footprints {
    root: PathBuf,
    hashable: HashSet<String>,
    tasks: Vec<Option<Followed>>,
    read: Mutex<Vec<Option<Read>>>,
}

#[derive(Debug)]
struct Followed {
    id: String,
    key: String,
    declared: BTreeSet<String>,
    kept: BTreeSet<String>,
    narrowed: bool,
}

#[derive(Debug)]
struct Read {
    files: BTreeSet<String>,
    covered: bool,
}

impl Footprints {
    #[must_use]
    pub fn new(root: &Path, hashable: HashSet<String>) -> Self {
        Self {
            root: fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf()),
            hashable,
            tasks: Vec::new(),
            read: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn follow(&mut self, id: &str, found: Option<(&Inputs, Declared)>) {
        self.tasks.push(found.map(|(inputs, declared)| Followed {
            id: id.to_owned(),
            key: footprint_key(inputs),
            declared: declared.files,
            kept: inputs.files.keys().cloned().collect(),
            narrowed: declared.narrowed,
        }));
        if let Ok(mut read) = self.read.lock() {
            read.push(None);
        }
    }

    #[must_use]
    pub fn stores(&self, place: usize) -> bool {
        let Some(Some(task)) = self.tasks.get(place) else {
            return true;
        };
        !task.narrowed
            || self.read.lock().is_ok_and(|read| {
                read.get(place)
                    .and_then(Option::as_ref)
                    .is_some_and(|read| read.covered)
            })
    }

    #[must_use]
    pub fn recorded(&self) -> BTreeMap<String, Footprint> {
        let Ok(read) = self.read.lock() else {
            return BTreeMap::new();
        };
        self.tasks
            .iter()
            .zip(read.iter())
            .filter_map(|(task, read)| {
                let (task, read) = (task.as_ref()?, read.as_ref()?);
                Some((
                    task.id.clone(),
                    Footprint {
                        key: task.key.clone(),
                        read: read.files.clone(),
                        known: task.declared.clone(),
                    },
                ))
            })
            .collect()
    }
}

impl axle_run::Reads for Footprints {
    fn seen(&self, place: usize, read: &BTreeSet<PathBuf>, since: SystemTime) {
        let Some(Some(task)) = self.tasks.get(place) else {
            return;
        };
        let files: BTreeSet<String> = read
            .iter()
            .filter_map(|path| {
                let inside = path.strip_prefix(&self.root).ok()?;
                let file = RelativePath::new(inside);
                let written = fs::metadata(path)
                    .and_then(|found| found.modified())
                    .is_ok_and(|modified| modified >= since);
                (self.hashable.contains(file.as_str()) && !written)
                    .then(|| file.as_str().to_owned())
            })
            .collect();
        let covered = files.iter().all(|file| task.kept.contains(file));
        if let Ok(mut all) = self.read.lock()
            && let Some(slot) = all.get_mut(place)
        {
            *slot = Some(Read { files, covered });
        }
    }
}
