use std::collections::VecDeque;

use axle_config::Input;
use axle_paths::RelativePath;
use axle_repository::Workspace;

use crate::{Builder, Globals, Inputs, TaskId};

#[derive(Debug, Clone, Default)]
pub struct Changed {
    pub files: Vec<RelativePath>,
    pub lockfile: Vec<usize>,
    pub everything: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    Changed(Vec<RelativePath>),
    Lockfile,
    Everything(Vec<RelativePath>),
    Dependent { through: usize },
}

#[must_use]
pub fn affected(
    workspace: &Workspace,
    changed: &Changed,
    global: Option<&Globals>,
) -> Vec<Option<Reason>> {
    reasons(workspace, changed, &Sorted::new(workspace, changed, global))
}

fn reasons(workspace: &Workspace, changed: &Changed, sorted: &Sorted<'_>) -> Vec<Option<Reason>> {
    let packages = &workspace.packages;
    let Sorted {
        files,
        outside,
        everything,
    } = sorted;
    let mut own = vec![Vec::new(); packages.len()];
    for (file, owner) in files {
        if let Some(position) = owner {
            own[*position].push((*file).clone());
        }
    }
    let mut reasons: Vec<Option<Reason>> = own
        .into_iter()
        .map(|files| (!files.is_empty()).then_some(Reason::Changed(files)))
        .collect();
    for &position in &changed.lockfile {
        reasons[position].get_or_insert(Reason::Lockfile);
    }
    if *everything {
        for reason in &mut reasons {
            reason.get_or_insert_with(|| Reason::Everything(outside.clone()));
        }
        return reasons;
    }
    spread(&mut reasons, workspace.dependencies().iter(), |through| {
        Reason::Dependent { through }
    });
    reasons
}

fn spread<'a, T>(
    found: &mut [Option<T>],
    waits_for: impl ExactSizeIterator<Item = &'a Vec<usize>>,
    through: impl Fn(usize) -> T,
) {
    let dependents = crate::dependents(waits_for);
    let mut queue: VecDeque<usize> = (0..found.len())
        .filter(|&position| found[position].is_some())
        .collect();
    while let Some(position) = queue.pop_front() {
        for &dependent in &dependents[position] {
            if found[dependent].is_none() {
                found[dependent] = Some(through(position));
                queue.push_back(dependent);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    Input { file: RelativePath, entry: String },
    Changed(Vec<RelativePath>),
    Lockfile,
    Everything(Vec<RelativePath>),
    Project(Reason),
}

#[derive(Debug)]
pub struct Explained {
    pub chain: Vec<TaskId>,
    pub cause: Cause,
}

pub(crate) enum Hit {
    Own(Cause),
    Waits(usize),
}

impl Builder<'_> {
    pub(crate) fn causes(
        &self,
        changed: &Changed,
        global: Option<&Globals>,
        by_task: bool,
    ) -> Vec<Option<Hit>> {
        let sorted = Sorted::new(self.workspace, changed, global);
        let reasons = reasons(self.workspace, changed, &sorted);
        let mut hits: Vec<Option<Hit>> = (0..self.nodes.len())
            .map(|position| {
                let entries = self.settings[position].inputs().filter(|_| by_task);
                let cause = match entries {
                    Some(entries) => self.input_cause(position, entries, changed, &sorted),
                    None => project_cause(self.nodes[position].package, &reasons, changed, &sorted),
                };
                cause.map(Hit::Own)
            })
            .collect();
        spread(&mut hits, self.waits_for.iter(), Hit::Waits);
        hits
    }

    fn input_cause(
        &self,
        position: usize,
        entries: &[Input],
        changed: &Changed,
        sorted: &Sorted<'_>,
    ) -> Option<Cause> {
        if sorted.everything {
            return Some(Cause::Everything(sorted.outside.clone()));
        }
        let package = self.nodes[position].package;
        if package.is_some_and(|package| changed.lockfile.contains(&package)) {
            return Some(Cause::Lockfile);
        }
        let reach = self.reach(package);
        let inputs = |entries: &[Input]| {
            Inputs::new(
                self.workspace,
                &self.config.expand(entries),
                package,
                &reach,
            )
        };
        let all = inputs(entries);
        let (file, owner) = sorted
            .files
            .iter()
            .find(|(file, owner)| all.matches(file.as_str(), *owner))?;
        let entry = entries
            .iter()
            .filter(|entry| matches!(entry, Input::Glob(glob) if !glob.starts_with('!')))
            .find(|entry| inputs(std::slice::from_ref(entry)).matches(file.as_str(), *owner))
            .map_or_default(ToString::to_string);
        Some(Cause::Input {
            file: (*file).clone(),
            entry,
        })
    }

    pub(crate) fn explain(&self, hits: &[Option<Hit>], position: usize) -> Option<Explained> {
        let mut chain = vec![self.id(&self.nodes[position])];
        let mut hit = hits[position].as_ref()?;
        loop {
            match hit {
                Hit::Own(cause) => {
                    return Some(Explained {
                        chain,
                        cause: cause.clone(),
                    });
                }
                Hit::Waits(through) => {
                    chain.push(self.id(&self.nodes[*through]));
                    hit = hits[*through].as_ref()?;
                }
            }
        }
    }
}

fn project_cause(
    package: Option<usize>,
    reasons: &[Option<Reason>],
    changed: &Changed,
    sorted: &Sorted<'_>,
) -> Option<Cause> {
    match package {
        Some(package) => reasons[package].clone().map(Cause::Project),
        None if sorted.everything => Some(Cause::Everything(sorted.outside.clone())),
        None => (!sorted.files.is_empty()).then(|| Cause::Changed(changed.files.clone())),
    }
}

struct Sorted<'a> {
    files: Vec<(&'a RelativePath, Option<usize>)>,
    outside: Vec<RelativePath>,
    everything: bool,
}

impl<'a> Sorted<'a> {
    fn new(workspace: &Workspace, changed: &'a Changed, global: Option<&Globals>) -> Self {
        let folders = workspace.folders();
        let files: Vec<(&RelativePath, Option<usize>)> = changed
            .files
            .iter()
            .map(|file| (file, folders.owner(file.as_str())))
            .collect();
        let outside: Vec<RelativePath> = files
            .iter()
            .filter(|(file, owner)| {
                owner.is_none() && global.is_none_or(|global| global.matches(file.as_str()))
            })
            .map(|(file, _)| (*file).clone())
            .collect();
        Self {
            everything: changed.everything || !outside.is_empty(),
            files,
            outside,
        }
    }
}
