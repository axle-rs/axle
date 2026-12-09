use std::collections::{BTreeSet, HashMap};

use serde::Deserialize;
use serde_json::Value;

use super::{Closure, Error, Importer, parse_error};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lock {
    lockfile_version: u32,
    #[serde(default)]
    workspaces: HashMap<String, Workspace>,
    #[serde(default)]
    packages: HashMap<String, Vec<Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Workspace {
    name: Option<String>,
    #[serde(default)]
    dependencies: HashMap<String, String>,
    #[serde(default)]
    dev_dependencies: HashMap<String, String>,
    #[serde(default)]
    optional_dependencies: HashMap<String, String>,
    #[serde(default)]
    peer_dependencies: HashMap<String, String>,
}

const INSTALLED: [&str; 3] = ["dependencies", "optionalDependencies", "peerDependencies"];

pub(crate) fn read(text: &str, importers: &[Importer<'_>]) -> Result<Vec<BTreeSet<String>>, Error> {
    let lock: Lock = serde_json::from_str(&without_trailing_commas(text))
        .map_err(|error| parse_error(&error))?;
    if lock.lockfile_version > 2 {
        return Err(Error::Version(lock.lockfile_version.to_string()));
    }
    Ok(importers
        .iter()
        .map(|importer| {
            let key = axle_paths::prefix(importer.path);
            let mut closure = Closure::new();
            let Some(workspace) = lock.workspaces.get(key) else {
                return closure.finish();
            };
            let location: Vec<&str> = match (key, workspace.name.as_deref()) {
                ("", _) | (_, None) => Vec::new(),
                (_, Some(name)) => vec![name],
            };
            let direct = [
                &workspace.dependencies,
                &workspace.dev_dependencies,
                &workspace.optional_dependencies,
                &workspace.peer_dependencies,
            ];
            for name in direct.into_iter().flat_map(HashMap::keys) {
                visit(&lock, &mut closure, &location, name);
            }
            while let Some(current) = closure.next() {
                let meta = lock.packages[&current].iter().find(|part| part.is_object());
                let location = crate::nested(&current);
                let names = INSTALLED
                    .iter()
                    .filter_map(|field| meta?.get(field)?.as_object())
                    .flat_map(serde_json::Map::keys);
                for name in names {
                    visit(&lock, &mut closure, &location, name);
                }
            }
            closure.finish()
        })
        .collect())
}

fn visit(lock: &Lock, closure: &mut Closure<String>, location: &[&str], name: &str) {
    for depth in (0..=location.len()).rev() {
        let mut key = location[..depth].join("/");
        if !key.is_empty() {
            key.push('/');
        }
        key.push_str(name);
        if let Some(entry) = lock.packages.get(&key) {
            let identity = entry.first().and_then(Value::as_str).unwrap_or_default();
            if !identity.contains("@workspace:") {
                closure.visit(key, identity);
            }
            return;
        }
    }
}

fn without_trailing_commas(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars();
    let mut in_string = false;
    let mut escaped = false;
    while let Some(next) = chars.next() {
        if in_string {
            in_string = escaped || next != '"';
            escaped = !escaped && next == '\\';
        } else if next == '"' {
            in_string = true;
        } else if next == ',' {
            let rest = chars.clone().find(|later| !later.is_whitespace());
            if matches!(rest, Some('}' | ']')) {
                continue;
            }
        }
        result.push(next);
    }
    result
}
