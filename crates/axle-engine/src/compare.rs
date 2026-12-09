use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fmt;

use axle_config::Config;
use axle_lockfiles::Importer;
use axle_repository::{Kind, Workspace};
use axle_scm::{Changes, Comparison, Reference, Source};
use axle_task_graph::{Changed, Globals, Reason, Request};

use crate::failed::Failed;

#[derive(Debug, Clone, Default)]
pub struct Compare {
    pub base: Option<String>,
    pub head: Option<String>,
}

#[derive(Debug)]
pub struct Found {
    pub changes: Changes,
    pub changed: Changed,
    pub reasons: Vec<Option<Reason>>,
    pub lockfile: Option<&'static str>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug)]
pub enum Warning {
    ShallowHistory {
        base: String,
    },
    UnreadableLockfile {
        file: &'static str,
        reference: String,
        reason: String,
    },
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShallowHistory { base } => write!(
                f,
                "the history in this clone doesn't reach back to where it left {base}, so every package counts as affected"
            ),
            Self::UnreadableLockfile {
                file,
                reference,
                reason,
            } => write!(
                f,
                "Axle couldn't read {file} at {reference}, so every package counts as affected: {reason}"
            ),
        }
    }
}

pub fn find(workspace: &Workspace, config: &Config, compare: &Compare) -> Result<Found, Failed> {
    let global = Globals::of(config);
    let mut comparison = Comparison::new(compare.base.clone(), compare.head.clone(), |name| {
        env::var(name).ok()
    });
    if comparison.base.is_none() {
        comparison.base = config.base.as_ref().map(|found| Reference {
            name: found.value.clone(),
            source: Source::Setting,
        });
    }
    compare_with(workspace, &comparison, global.as_ref())
}

fn compare_with(
    workspace: &Workspace,
    comparison: &Comparison,
    global: Option<&Globals>,
) -> Result<Found, Failed> {
    let changes = axle_scm::changes(&workspace.root, comparison).map_err(Failed::from)?;
    let mut warnings = Vec::new();
    let mut inputs = Changed {
        everything: changes.shallow,
        ..Changed::default()
    };
    if changes.shallow {
        warnings.push(Warning::ShallowHistory {
            base: changes.base.clone(),
        });
    }
    let lockfiles = workspace.package_manager.lockfiles();
    let mut lockfile = None;
    for file in &changes.files {
        if let Some(name) = lockfiles.iter().find(|name| **name == file.as_str()) {
            lockfile = Some(*name);
        } else if let Some(found) = workspace
            .plugin_lockfiles
            .iter()
            .find(|found| found.file == file.as_str())
        {
            inputs.lockfile.extend(
                workspace
                    .packages
                    .iter()
                    .enumerate()
                    .filter(|(_, package)| package.plugin.as_ref() == Some(&found.plugin))
                    .map(|(position, _)| position),
            );
        } else {
            inputs.files.push(file.clone());
        }
    }
    if let Some(file) = lockfile {
        match uses(workspace, &changes, file) {
            Ok(Some(packages)) => inputs.lockfile.extend(packages),
            Ok(None) => inputs.everything = true,
            Err(warning) => {
                inputs.everything = true;
                warnings.push(warning);
            }
        }
    }
    let reasons = axle_task_graph::affected(workspace, &inputs, global);
    Ok(Found {
        changes,
        changed: inputs,
        reasons,
        lockfile,
        warnings,
    })
}

fn uses(
    workspace: &Workspace,
    changes: &Changes,
    file: &'static str,
) -> Result<Option<Vec<usize>>, Warning> {
    let importers = importers(workspace);
    let offset = usize::from(workspace.kind == Kind::Monorepo);
    let head = changes
        .head
        .clone()
        .unwrap_or_else(|| "the working tree".to_owned());
    let read = |text: Result<Option<String>, axle_scm::Error>, reference: &str| {
        let unreadable = |reason: String| Warning::UnreadableLockfile {
            file,
            reference: reference.to_owned(),
            reason,
        };
        match text.map_err(|error| unreadable(error.to_string()))? {
            Some(text) => axle_lockfiles::read(file, &text, &importers)
                .map(|lockfile| lockfile.uses)
                .map_err(|error| unreadable(error.to_string())),
            None => Ok(vec![BTreeSet::new(); importers.len()]),
        }
    };
    let before = read(
        axle_scm::read_at_base(&workspace.root, changes, file),
        &changes.base,
    )?;
    let after = read(
        axle_scm::read_at_head(&workspace.root, changes, file),
        &head,
    )?;
    let differs: Vec<usize> = before
        .iter()
        .zip(&after)
        .enumerate()
        .filter(|(_, (before, after))| before != after)
        .map(|(position, _)| position)
        .collect();
    if offset == 1 && differs.first() == Some(&0) {
        return Ok(None);
    }
    Ok(Some(
        differs
            .into_iter()
            .map(|position| position - offset)
            .collect(),
    ))
}

#[must_use]
pub fn importers(workspace: &Workspace) -> Vec<Importer<'_>> {
    let mut importers = Vec::with_capacity(workspace.packages.len() + 1);
    if workspace.kind == Kind::Monorepo {
        importers.push(Importer {
            path: ".",
            ranges: &workspace.root_ranges,
        });
    }
    importers.extend(workspace.packages.iter().map(|package| Importer {
        path: package.path.as_str(),
        ranges: &package.ranges,
    }));
    importers
}

pub fn request(
    workspace: &Workspace,
    config: &Config,
    mut request: Request,
    affected: bool,
    compare: &Compare,
    warn: &mut dyn FnMut(&Warning),
) -> Result<(Request, Option<Found>), Failed> {
    let global = Globals::of(config);
    let ranges = axle_task_graph::ranges(&request.filters).map_err(Failed::from)?;
    let mut changed = HashMap::new();
    for range in ranges {
        let reference = |name: &str| Reference {
            name: name.to_owned(),
            source: Source::Option("--filter"),
        };
        let comparison = Comparison {
            base: Some(reference(&range.base)),
            head: range.head.as_deref().map(reference),
        };
        let found = compare_with(workspace, &comparison, global.as_ref())?;
        found.warnings.iter().for_each(&mut *warn);
        let direct = found
            .reasons
            .iter()
            .map(|reason| !matches!(reason, None | Some(Reason::Dependent { .. })))
            .collect();
        changed.insert(range, direct);
    }
    request.changed = changed;
    if !affected {
        return Ok((request, None));
    }
    let found = find(workspace, config, compare)?;
    found.warnings.iter().for_each(warn);
    Ok((narrowed(request, &found), Some(found)))
}

#[must_use]
pub fn narrowed(request: Request, found: &Found) -> Request {
    Request {
        affected: Some(found.reasons.iter().map(Option::is_some).collect()),
        changes: Some(found.changed.clone()),
        ..request
    }
}

impl Warning {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::ShallowHistory { .. } => "history-too-short",
            Self::UnreadableLockfile { .. } => "lockfile-unreadable",
        }
    }

    #[must_use]
    pub const fn hint(&self) -> &'static str {
        match self {
            Self::ShallowHistory { .. } => {
                "Fetch all of it, for example with fetch-depth: 0 in actions/checkout on GitHub Actions."
            }
            Self::UnreadableLockfile { .. } => {
                "Resolve any merge conflict in the lockfile and install again, or update Axle if it doesn't read this lockfile's format yet."
            }
        }
    }
}
