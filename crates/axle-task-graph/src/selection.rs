use std::collections::{BTreeMap, BTreeSet, HashMap};

use axle_config::{CHANGED_FILES, TEST_FILES};
use axle_globwalk::Matcher;
use axle_paths::RelativePath;
use axle_repository::Workspace;

use crate::{Changed, Globals, Inputs};

const TEST_PATTERNS: [&str; 2] = [
    "**/*.{test,spec}.{js,jsx,mjs,cjs,ts,tsx,mts,cts}",
    "**/__tests__/**/*.{js,jsx,mjs,cjs,ts,tsx,mts,cts}",
];
pub(crate) const LONGEST_LIST: usize = 8000;

#[derive(Debug, Clone, Default)]
pub struct Impact {
    pub changed: Changed,
    pub reaches: BTreeMap<String, BTreeSet<RelativePath>>,
    pub missing: BTreeSet<RelativePath>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Files {
        changed: Vec<RelativePath>,
        tests: Vec<Test>,
        deleted: Vec<RelativePath>,
    },
    All(All),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Test {
    pub file: RelativePath,
    pub reaches: Vec<RelativePath>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum All {
    NotCompared,
    Root,
    Everything,
    Lockfile,
    NothingRead,
    Untraced(RelativePath),
    Deleted(RelativePath),
    TooLong(usize),
}

pub(crate) struct Selector<'a> {
    impact: &'a Impact,
    global: Option<&'a Globals>,
    owners: Vec<Option<usize>>,
    reaching: HashMap<usize, Vec<(&'a str, &'a BTreeSet<RelativePath>)>>,
    matchers: HashMap<Vec<String>, Matcher>,
    pub(crate) every: bool,
}

impl<'a> Selector<'a> {
    pub(crate) fn new(
        workspace: &Workspace,
        impact: &'a Impact,
        global: Option<&'a Globals>,
        every: bool,
    ) -> Self {
        let folders = workspace.folders();
        let mut reaching: HashMap<usize, Vec<_>> = HashMap::new();
        for (file, reached) in &impact.reaches {
            if let Some(owner) = folders.owner(file) {
                reaching
                    .entry(owner)
                    .or_default()
                    .push((file.as_str(), reached));
            }
        }
        Self {
            owners: impact
                .changed
                .files
                .iter()
                .map(|file| folders.owner(file.as_str()))
                .collect(),
            impact,
            global,
            reaching,
            matchers: HashMap::new(),
            every,
        }
    }

    pub(crate) fn select(
        &mut self,
        workspace: &Workspace,
        package: Option<usize>,
        reach: &[usize],
        inputs: Option<&Inputs>,
        config: &axle_config::Task,
    ) -> Selection {
        let Some(package) = package else {
            return Selection::All(All::Root);
        };
        let read = match self.read(package, reach, inputs) {
            Ok(read) => read,
            Err(all) => return Selection::All(all),
        };
        let folder = workspace.packages[package].path.as_str();
        let patterns: Vec<String> = test_patterns(config)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let matcher = self
            .matchers
            .entry(patterns)
            .or_insert_with_key(|patterns| {
                Matcher::new(patterns.iter().map(String::as_str)).unwrap_or_default()
            });
        let tests: Vec<Test> = self
            .reaching
            .get(&package)
            .into_iter()
            .flatten()
            .filter(|(file, _)| {
                axle_paths::inside(file, folder).is_some_and(|inside| matcher.matches(inside))
            })
            .filter_map(|(file, reached)| {
                let reaches: Vec<RelativePath> = read
                    .iter()
                    .filter(|changed| reached.contains(changed))
                    .map(|changed| (*changed).clone())
                    .collect();
                (!reaches.is_empty()).then(|| Test {
                    file: RelativePath::new(std::path::Path::new(file)),
                    reaches,
                })
            })
            .collect();
        if let Some(untraced) = read
            .iter()
            .find(|file| !tests.iter().any(|test| test.reaches.contains(file)))
        {
            return Selection::All(All::Untraced((*untraced).clone()));
        }
        let (deleted, changed) = read
            .into_iter()
            .cloned()
            .partition(|file| self.impact.missing.contains(file));
        Selection::Files {
            changed,
            tests,
            deleted,
        }
    }

    fn read(
        &self,
        package: usize,
        reach: &[usize],
        inputs: Option<&Inputs>,
    ) -> Result<Vec<&'a RelativePath>, All> {
        let changed = &self.impact.changed;
        if changed.everything {
            return Err(All::Everything);
        }
        if changed
            .lockfile
            .iter()
            .any(|place| *place == package || reach.contains(place))
        {
            return Err(All::Lockfile);
        }
        let mut read = Vec::new();
        for (file, owner) in changed.files.iter().zip(&self.owners) {
            if owner.is_none()
                && self
                    .global
                    .is_none_or(|global| global.matches(file.as_str()))
            {
                return Err(All::Everything);
            }
            let reads = match inputs {
                Some(inputs) => inputs.matches(file.as_str(), *owner),
                None => owner.is_some_and(|owner| owner == package || reach.contains(&owner)),
            };
            if reads {
                read.push(file);
            }
        }
        if read.is_empty() {
            return Err(All::NothingRead);
        }
        Ok(read)
    }
}

pub(crate) fn test_patterns(config: &axle_config::Task) -> Vec<&str> {
    config.test_files().map_or_else(
        || TEST_PATTERNS.to_vec(),
        |patterns| patterns.iter().map(String::as_str).collect(),
    )
}

pub(crate) fn apply(
    config: &mut axle_config::Task,
    folder: &RelativePath,
    selection: Option<Selection>,
) -> Option<Selection> {
    if !config.names_files() {
        return selection;
    }
    let mut selection = selection.unwrap_or(Selection::All(All::NotCompared));
    if let Selection::Files {
        changed,
        tests,
        deleted,
    } = &selection
    {
        let mut expanded = Vec::new();
        let mut length = 0;
        let mut listed = 0;
        for argument in config.arguments() {
            let files: Vec<&RelativePath> = match argument.as_str() {
                CHANGED_FILES => changed.iter().collect(),
                TEST_FILES => tests.iter().map(|test| &test.file).collect(),
                _ => {
                    expanded.push(argument.clone());
                    continue;
                }
            };
            for file in files {
                let path = axle_paths::seen_from(file.as_str(), folder.as_str());
                length += path.len() + 1;
                listed += 1;
                expanded.push(path);
            }
        }
        let uses_changed = config
            .arguments()
            .iter()
            .any(|argument| argument == CHANGED_FILES);
        if uses_changed && let Some(file) = deleted.first() {
            selection = Selection::All(All::Deleted(file.clone()));
        } else if length > LONGEST_LIST {
            selection = Selection::All(All::TooLong(listed));
        } else {
            replace(config, expanded);
            return Some(selection);
        }
    }
    let fallback = config.fallback_arguments().map_or_else(
        || {
            config
                .arguments()
                .iter()
                .filter(|argument| *argument != CHANGED_FILES && *argument != TEST_FILES)
                .cloned()
                .collect()
        },
        <[String]>::to_vec,
    );
    replace(config, fallback);
    Some(selection)
}

fn replace(config: &mut axle_config::Task, arguments: Vec<String>) {
    if let Some(found) = &mut config.arguments {
        found.value = arguments;
    }
}
