use std::collections::{BTreeMap, BTreeSet};

use crate::Inputs;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    Added,
    Changed,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Difference {
    File {
        path: String,
        change: Change,
    },
    Variable {
        name: String,
        change: Change,
    },
    Command {
        command: String,
        change: Change,
    },
    Dependency {
        task: String,
        change: Change,
    },
    Version {
        name: String,
        before: Vec<String>,
        after: Vec<String>,
    },
    Arguments {
        before: Vec<String>,
        after: Vec<String>,
    },
    Setting {
        what: &'static str,
        before: String,
        after: String,
    },
}

#[must_use]
pub fn differences(before: &Inputs, after: &Inputs) -> Vec<Difference> {
    let mut found = Vec::new();
    for (path, change) in compare(&before.files, &after.files) {
        found.push(Difference::File { path, change });
    }
    for (name, change) in compare(&before.env, &after.env) {
        found.push(Difference::Variable { name, change });
    }
    for (command, change) in compare(&before.commands, &after.commands) {
        found.push(Difference::Command { command, change });
    }
    for (task, change) in compare(&before.dependencies, &after.dependencies) {
        found.push(Difference::Dependency { task, change });
    }
    let (old, new) = (versions(&before.uses), versions(&after.uses));
    for name in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        let before = old.get(name).cloned().unwrap_or_default();
        let after = new.get(name).cloned().unwrap_or_default();
        if before != after {
            found.push(Difference::Version {
                name: (*name).to_owned(),
                before,
                after,
            });
        }
    }
    found.extend(setting_differences(before, after));
    found
}

fn setting_differences(before: &Inputs, after: &Inputs) -> Vec<Difference> {
    let mut found = Vec::new();
    if before.arguments != after.arguments {
        found.push(Difference::Arguments {
            before: before.arguments.clone(),
            after: after.arguments.clone(),
        });
    }
    let shown =
        |value: &Option<String>, empty: &str| value.clone().unwrap_or_else(|| empty.to_owned());
    for (what, old, new, empty) in [
        (
            "the command",
            &before.command,
            &after.command,
            "the package.json script",
        ),
        ("the variant", &before.variant, &after.variant, "none"),
    ] {
        if old != new {
            found.push(Difference::Setting {
                what,
                before: shown(old, empty),
                after: shown(new, empty),
            });
        }
    }
    let (old, new) = (&before.runtime, &after.runtime);
    let runtime = [
        ("the operating system", &old.os, &new.os),
        ("the processor type", &old.arch, &new.arch),
        (
            "the package manager",
            &old.package_manager,
            &new.package_manager,
        ),
        ("the version of Axle", &old.axle, &new.axle),
    ];
    for (what, before, after) in runtime {
        if before != after {
            found.push(Difference::Setting {
                what,
                before: before.clone(),
                after: after.clone(),
            });
        }
    }
    if old.node != new.node {
        found.push(Difference::Setting {
            what: "the version of node",
            before: shown(&old.node, "none"),
            after: shown(&new.node, "none"),
        });
    }
    found
}

fn compare<V: PartialEq>(
    before: &BTreeMap<String, V>,
    after: &BTreeMap<String, V>,
) -> Vec<(String, Change)> {
    let mut found: Vec<(String, Change)> = before
        .iter()
        .filter_map(|(key, value)| match after.get(key) {
            None => Some((key.clone(), Change::Removed)),
            Some(other) if other != value => Some((key.clone(), Change::Changed)),
            Some(_) => None,
        })
        .collect();
    found.extend(
        after
            .keys()
            .filter(|key| !before.contains_key(*key))
            .map(|key| (key.clone(), Change::Added)),
    );
    found.sort();
    found
}

fn versions(uses: &BTreeSet<String>) -> BTreeMap<&str, Vec<String>> {
    let mut found: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for item in uses {
        let split = item
            .match_indices('@')
            .map(|(at, _)| at)
            .find(|&at| at > 0 && !item[..at].ends_with('/'));
        let (name, version) = match split {
            Some(at) => (&item[..at], &item[at + 1..]),
            None => (item.as_str(), ""),
        };
        found.entry(name).or_default().push(version.to_owned());
    }
    found
}
