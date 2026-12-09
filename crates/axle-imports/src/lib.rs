mod scan;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use axle_paths::RelativePath;
use ignore::WalkBuilder;
use rayon::iter::{IntoParallelIterator, ParallelIterator};
use serde::{Deserialize, Serialize};

pub use crate::scan::specifiers;

pub const EXTENSIONS: [&str; 8] = ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"];
const KEPT: &str = ".axle/imports.json";
const VERSION: u32 = 1;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    version: u32,
    files: BTreeMap<String, Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    size: u64,
    modified: u128,
    imports: Vec<String>,
}

struct Found {
    name: String,
    path: PathBuf,
    size: u64,
    modified: u128,
}

fn sources(root: &Path) -> Vec<Found> {
    WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .filter_entry(|entry| !axle_paths::skipped(entry.file_name()))
        .build()
        .flatten()
        .filter(|entry| {
            entry.file_type().is_some_and(|kind| kind.is_file())
                && entry
                    .path()
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| EXTENSIONS.contains(&extension))
        })
        .filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            let modified = metadata
                .modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_nanos();
            Some(Found {
                name: RelativePath::new(entry.path().strip_prefix(root).ok()?).to_string(),
                path: entry.path().to_path_buf(),
                size: metadata.len(),
                modified,
            })
        })
        .collect()
}

#[must_use]
pub fn imports(root: &Path) -> BTreeMap<String, Vec<String>> {
    let kept_at = root.join(KEPT);
    let kept = fs::read(&kept_at)
        .ok()
        .and_then(|text| serde_json::from_slice::<Kept>(&text).ok())
        .filter(|kept| kept.version == VERSION)
        .unwrap_or_default();
    let found: Vec<(String, Entry, bool)> = sources(root)
        .into_par_iter()
        .map(|found| match kept.files.get(&found.name) {
            Some(entry) if entry.size == found.size && entry.modified == found.modified => {
                (found.name, entry.clone(), false)
            }
            _ => {
                let text = fs::read_to_string(&found.path).unwrap_or_default();
                let entry = Entry {
                    size: found.size,
                    modified: found.modified,
                    imports: specifiers(&text),
                };
                (found.name, entry, true)
            }
        })
        .collect();
    let changed = found.len() != kept.files.len() || found.iter().any(|(_, _, fresh)| *fresh);
    let kept = Kept {
        version: VERSION,
        files: found
            .into_iter()
            .map(|(name, entry, _)| (name, entry))
            .collect(),
    };
    if changed
        && let Some(folder) = kept_at.parent()
        && fs::create_dir_all(folder).is_ok()
    {
        let bytes =
            serde_json::to_vec(&kept).expect("the scanned imports always serialize to JSON");
        let _ = fs::write(&kept_at, bytes);
    }
    kept.files
        .into_iter()
        .map(|(name, entry)| (name, entry.imports))
        .collect()
}
