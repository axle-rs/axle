use std::collections::{BTreeSet, HashMap};

use serde::Deserialize;

use super::{Closure, Error, Importer, parse_error, pinned};

const METADATA: &str = "__metadata";

pub(crate) fn read(text: &str, importers: &[Importer<'_>]) -> Result<Vec<BTreeSet<String>>, Error> {
    if super::yarn_classic(text) {
        classic(text, importers)
    } else if text.contains(METADATA) {
        modern(text, importers)
    } else {
        Err(Error::Version("unknown".to_owned()))
    }
}

#[derive(Deserialize)]
struct Modern {
    resolution: Option<String>,
    #[serde(default)]
    dependencies: HashMap<String, String>,
}

fn modern(text: &str, importers: &[Importer<'_>]) -> Result<Vec<BTreeSet<String>>, Error> {
    let mut lock: HashMap<String, Modern> =
        serde_saphyr::from_str(text).map_err(|error| parse_error(&error))?;
    lock.remove(METADATA);
    let mut descriptors = HashMap::new();
    let mut resolutions = HashMap::new();
    let mut workspaces = HashMap::new();
    for (key, entry) in &lock {
        for descriptor in key.split(", ") {
            descriptors.insert(descriptor, entry);
        }
        let Some(resolution) = entry.resolution.as_deref() else {
            continue;
        };
        resolutions.insert(resolution, entry);
        if let Some((_, path)) = resolution.split_once("@workspace:") {
            workspaces.insert(path, entry);
        }
    }
    let follow = |closure: &mut Closure<String>, entry: &Modern| {
        for (name, range) in &entry.dependencies {
            let found = descriptors
                .get(format!("{name}@{range}").as_str())
                .and_then(|found| found.resolution.as_deref());
            if let Some(resolution) = found.filter(|found| !found.contains("@workspace:")) {
                closure.visit(resolution.to_owned(), resolution);
            }
        }
    };
    Ok(importers
        .iter()
        .map(|importer| {
            let mut closure = Closure::new();
            if let Some(workspace) = workspaces.get(importer.path) {
                follow(&mut closure, workspace);
            }
            while let Some(resolution) = closure.next() {
                if let Some(entry) = resolutions.get(resolution.as_str()) {
                    follow(&mut closure, entry);
                }
            }
            closure.finish()
        })
        .collect())
}

#[derive(Default)]
struct Classic {
    version: String,
    resolved: Option<String>,
    checked: bool,
    dependencies: Vec<(String, String)>,
}

fn classic(text: &str, importers: &[Importer<'_>]) -> Result<Vec<BTreeSet<String>>, Error> {
    let mut entries: Vec<Classic> = Vec::new();
    let mut descriptors: HashMap<String, usize> = HashMap::new();
    let mut listing = false;
    for (number, line) in text.lines().enumerate() {
        let content = line.trim();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        let broken = || Error::Parse(format!("line {} isn't understood", number + 1));
        match line.len() - line.trim_start().len() {
            0 => {
                let keys = content.strip_suffix(':').ok_or_else(broken)?;
                for descriptor in keys.split(", ") {
                    descriptors.insert(unquote(descriptor).to_owned(), entries.len());
                }
                entries.push(Classic::default());
                listing = false;
            }
            2 => {
                let entry = entries.last_mut().ok_or_else(broken)?;
                if let Some(section) = content.strip_suffix(':') {
                    listing = matches!(section, "dependencies" | "optionalDependencies");
                } else {
                    listing = false;
                    let (key, value) = pair(content);
                    match key {
                        "version" => value.clone_into(&mut entry.version),
                        "resolved" => entry.resolved = Some(value.to_owned()),
                        "integrity" => entry.checked = true,
                        _ => {}
                    }
                }
            }
            4 if listing => {
                let entry = entries.last_mut().ok_or_else(broken)?;
                let (name, range) = pair(content);
                entry.dependencies.push((name.to_owned(), range.to_owned()));
            }
            _ => {}
        }
    }
    let identity = |descriptor: &str, entry: &Classic| {
        let version = pinned(&entry.version, entry.resolved.as_deref(), entry.checked);
        format!("{}@{version}", crate::descriptor_name(descriptor))
    };
    Ok(importers
        .iter()
        .map(|importer| {
            let mut closure = Closure::new();
            for (dependency, range) in importer.ranges {
                let descriptor = format!("{dependency}@{range}");
                if let Some(&place) = descriptors.get(&descriptor) {
                    closure.visit(place, &identity(&descriptor, &entries[place]));
                }
            }
            while let Some(place) = closure.next() {
                for (dependency, range) in &entries[place].dependencies {
                    let descriptor = format!("{dependency}@{range}");
                    if let Some(&found) = descriptors.get(&descriptor) {
                        closure.visit(found, &identity(&descriptor, &entries[found]));
                    }
                }
            }
            closure.finish()
        })
        .collect())
}

fn pair(content: &str) -> (&str, &str) {
    let split = if let Some(quoted) = content.strip_prefix('"') {
        quoted.find('"').map(|end| end + 2)
    } else {
        content.find(' ')
    };
    match split {
        Some(end) => (unquote(&content[..end]), unquote(content[end..].trim())),
        None => (unquote(content), ""),
    }
}

fn unquote(text: &str) -> &str {
    text.trim().trim_matches('"')
}
