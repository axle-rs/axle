use std::collections::{BTreeSet, HashMap};

use serde::Deserialize;
use serde_json::Value;

use super::{Closure, Error, Importer, parse_error};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lock {
    lockfile_version: Value,
    #[serde(default)]
    importers: HashMap<String, Project>,
    #[serde(default)]
    packages: HashMap<String, Package>,
    #[serde(default)]
    snapshots: HashMap<String, Package>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Project {
    #[serde(default)]
    dependencies: HashMap<String, Dependency>,
    #[serde(default)]
    dev_dependencies: HashMap<String, Dependency>,
    #[serde(default)]
    optional_dependencies: HashMap<String, Dependency>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Dependency {
    Detailed { version: String },
    Plain(String),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Package {
    #[serde(default)]
    dependencies: HashMap<String, String>,
    #[serde(default)]
    optional_dependencies: HashMap<String, String>,
}

pub(crate) fn read(text: &str, importers: &[Importer<'_>]) -> Result<Vec<BTreeSet<String>>, Error> {
    let lock: Lock = serde_saphyr::from_str(text).map_err(|error| parse_error(&error))?;
    let version = match &lock.lockfile_version {
        Value::String(version) => version.clone(),
        other => other.to_string(),
    };
    let legacy = version.starts_with("6.");
    if !version.starts_with("9.") && !legacy {
        return Err(Error::Version(version));
    }
    let package = |key: &str| {
        lock.snapshots
            .get(key)
            .or_else(|| lock.packages.get(&format!("/{key}")))
            .or_else(|| lock.packages.get(key))
    };
    Ok(importers
        .iter()
        .map(|importer| {
            let mut closure = Closure::new();
            if let Some(project) = lock.importers.get(importer.path) {
                let direct = [
                    &project.dependencies,
                    &project.dev_dependencies,
                    &project.optional_dependencies,
                ];
                for (name, dependency) in direct.into_iter().flatten() {
                    let version = match dependency {
                        Dependency::Detailed { version } | Dependency::Plain(version) => version,
                    };
                    if let Some(key) = key(name, version, legacy) {
                        closure.visit(key.clone(), &key);
                    }
                }
            }
            while let Some(current) = closure.next() {
                let Some(package) = package(&current) else {
                    continue;
                };
                for (name, version) in package
                    .dependencies
                    .iter()
                    .chain(&package.optional_dependencies)
                {
                    if let Some(key) = key(name, version, legacy) {
                        closure.visit(key.clone(), &key);
                    }
                }
            }
            closure.finish()
        })
        .collect())
}

fn key(name: &str, version: &str, legacy: bool) -> Option<String> {
    if version.starts_with("link:") {
        return None;
    }
    let plain = version.split('(').next().unwrap_or(version);
    if legacy && plain.contains(['/', ':']) {
        return Some(version.to_owned());
    }
    if plain.get(1..).is_some_and(|rest| rest.contains('@')) {
        Some(version.to_owned())
    } else {
        Some(format!("{name}@{version}"))
    }
}
