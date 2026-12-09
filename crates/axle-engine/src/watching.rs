use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use axle_config::{Config, Source, Sourced};
use axle_hash::Hash;
use axle_paths::RelativePath;
use axle_repository::Workspace;
use axle_run::Status;
use axle_task_graph::{Changed, EXEC, Globals, Plan, Reason, Task, TaskKind};

pub(crate) const CHANGED_PACKAGES: &str = "AXLE_CHANGED_PACKAGES";
pub const CHANGED_FILES: &str = "AXLE_CHANGED_FILES";

use crate::caching::{Planned, Prepared};
use crate::failed::Failed;

#[derive(Debug, Default)]
pub struct Selection {
    passed: HashMap<String, Hash>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    pub tasks: Vec<bool>,
    pub restart: Vec<String>,
}

impl Chosen {
    #[must_use]
    pub fn runs(&self) -> bool {
        self.tasks.contains(&true)
    }
}

impl Selection {
    pub fn record(&mut self, task: &str, status: Status, hash: Option<&Hash>) {
        match (status, hash) {
            (Status::Passed | Status::Cached, Some(hash)) => {
                self.passed.insert(task.to_owned(), hash.clone());
            }
            _ => {
                self.passed.remove(task);
            }
        }
    }

    pub fn choose(
        &self,
        plan: &Plan,
        prepared: &Prepared,
        root: &Path,
        changed: &[String],
    ) -> Result<Chosen, Failed> {
        let mut known = prepared.known.clone();
        let mut chosen = Chosen {
            tasks: vec![false; plan.tasks.len()],
            restart: Vec::new(),
        };
        for (place, (task, planned)) in plan.tasks.iter().zip(&prepared.tasks).enumerate() {
            let after = task
                .waits_for
                .iter()
                .any(|&dependency| chosen.tasks[dependency]);
            if task.kind == TaskKind::LongRunning {
                if task.config.restarts()
                    && (after || changed.iter().any(|file| inside(task, file)))
                {
                    chosen.restart.push(task.id.to_string());
                }
                continue;
            }
            let hash = if after && planned.pending.is_some() {
                None
            } else {
                current(planned, prepared, root, &mut known)?
            };
            chosen.tasks[place] =
                hash.is_none_or(|hash| self.passed.get(&planned.id) != Some(&hash));
        }
        Ok(chosen)
    }
}

fn current(
    planned: &Planned,
    prepared: &Prepared,
    root: &Path,
    known: &mut HashMap<String, Hash>,
) -> Result<Option<Hash>, Failed> {
    let (Some(pending), Some(inputs), Some(reader)) =
        (&planned.pending, &planned.inputs, prepared.reader)
    else {
        return Ok(planned.hash.clone());
    };
    let hash = axle_hash::settle(root, reader, inputs, pending, known)
        .map_err(Failed::from)?
        .hash();
    known.insert(planned.id.clone(), hash.clone());
    Ok(Some(hash))
}

fn inside(task: &Task, file: &str) -> bool {
    axle_paths::inside(file, task.folder.as_str()).is_some()
}

#[must_use]
pub fn affected(
    workspace: &Workspace,
    config: &Config,
    plan: &mut Plan,
    changed: &[String],
) -> Vec<bool> {
    let changed = Changed {
        files: changed
            .iter()
            .map(|file| RelativePath::new(Path::new(file)))
            .collect(),
        ..Changed::default()
    };
    let reasons = axle_task_graph::affected(workspace, &changed, Globals::of(config).as_ref());
    let outside = reasons.iter().flatten().find_map(|reason| match reason {
        Reason::Everything(files) => Some(files.as_slice()),
        _ => None,
    });
    let dependencies = workspace.dependencies();
    let positions = workspace.positions();
    plan.tasks
        .iter_mut()
        .map(|task| {
            let Some(&position) = positions.get(task.id.package.as_str()) else {
                return false;
            };
            if reasons[position].is_none() {
                return false;
            }
            let mut packages = Vec::new();
            let mut files: BTreeSet<&str> = outside
                .unwrap_or_default()
                .iter()
                .map(RelativePath::as_str)
                .collect();
            let mut seen = BTreeSet::from([position]);
            let mut pending = vec![position];
            while let Some(current) = pending.pop() {
                if let Some(Reason::Changed(own)) = &reasons[current] {
                    packages.push(workspace.packages[current].name.as_str());
                    files.extend(own.iter().map(RelativePath::as_str));
                }
                pending.extend(
                    dependencies[current]
                        .iter()
                        .filter(|dependency| seen.insert(**dependency)),
                );
            }
            packages.sort_unstable();
            let from = Source::Flag(EXEC);
            for (name, values) in [
                (CHANGED_PACKAGES, packages.join("\n")),
                (
                    CHANGED_FILES,
                    files.into_iter().collect::<Vec<_>>().join("\n"),
                ),
            ] {
                task.config
                    .set_env
                    .insert(name.to_owned(), Sourced::new(values, from.clone()));
            }
            true
        })
        .collect()
}

#[must_use]
pub fn narrow(plan: Plan, mut prepared: Prepared, kept: &[bool]) -> (Plan, Prepared) {
    prepared.tasks = only(std::mem::take(&mut prepared.tasks), kept);
    prepared.left_out = only(std::mem::take(&mut prepared.left_out), kept);
    prepared.environments = prepared
        .environments
        .take()
        .map(|environments| only(environments, kept));
    (plan.keep(kept), prepared)
}

fn only<T>(list: Vec<T>, kept: &[bool]) -> Vec<T> {
    list.into_iter()
        .zip(kept)
        .filter(|(_, keep)| **keep)
        .map(|(item, _)| item)
        .collect()
}
