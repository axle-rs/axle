use std::collections::{BTreeSet, HashMap};

use serde::Deserialize;

use super::{Closure, Error, Importer, parse_error, pinned};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lock {
    #[serde(default)]
    lockfile_version: u32,
    #[serde(default)]
    packages: HashMap<String, Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    version: Option<String>,
    resolved: Option<String>,
    integrity: Option<String>,
    #[serde(default)]
    link: bool,
    #[serde(default)]
    dependencies: HashMap<String, String>,
    #[serde(default)]
    dev_dependencies: HashMap<String, String>,
    #[serde(default)]
    optional_dependencies: HashMap<String, String>,
    #[serde(default)]
    peer_dependencies: HashMap<String, String>,
}

pub(crate) fn read(text: &str, importers: &[Importer<'_>]) -> Result<Vec<BTreeSet<String>>, Error> {
    let lock: Lock = serde_json::from_str(text).map_err(|error| parse_error(&error))?;
    if !matches!(lock.lockfile_version, 2 | 3) {
        return Err(Error::Version(lock.lockfile_version.to_string()));
    }
    Ok(importers
        .iter()
        .map(|importer| {
            let location = axle_paths::prefix(importer.path);
            let mut closure = Closure::new();
            if let Some(entry) = lock.packages.get(location) {
                let direct = [
                    &entry.dependencies,
                    &entry.dev_dependencies,
                    &entry.optional_dependencies,
                    &entry.peer_dependencies,
                ];
                for name in direct.into_iter().flat_map(HashMap::keys) {
                    visit(&lock, &mut closure, location, name);
                }
            }
            while let Some(current) = closure.next() {
                let entry = &lock.packages[&current];
                let installed = [
                    &entry.dependencies,
                    &entry.optional_dependencies,
                    &entry.peer_dependencies,
                ];
                for name in installed.into_iter().flat_map(HashMap::keys) {
                    visit(&lock, &mut closure, &current, name);
                }
            }
            closure.finish()
        })
        .collect())
}

fn visit(lock: &Lock, closure: &mut Closure<String>, from: &str, name: &str) {
    let mut folder = from;
    loop {
        let key = if folder.is_empty() {
            format!("node_modules/{name}")
        } else {
            format!("{folder}/node_modules/{name}")
        };
        if let Some(entry) = lock.packages.get(&key) {
            if !entry.link {
                let version = pinned(
                    entry.version.as_deref().unwrap_or_default(),
                    entry.resolved.as_deref(),
                    entry.integrity.is_some(),
                );
                closure.visit(key, &format!("{name}@{version}"));
            }
            return;
        }
        if folder.is_empty() {
            return;
        }
        folder = folder.rfind('/').map_or("", |end| &folder[..end]);
    }
}
