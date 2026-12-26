use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use axle_cache::{Snapshot, Watch};
use axle_globwalk::Matcher;
use axle_paths::RelativePath;
use axle_repository::Workspace;
use axle_task_access::Sandbox;
use axle_task_graph::Plan;

use crate::caching::Planned;

const KEPT: &str = ".axle";
use crate::edits::MANIFEST;
use crate::prune::INSTALL_FILES;

const PLUG_AND_PLAY: [&str; 2] = [".pnp.cjs", ".pnp.loader.mjs"];

#[derive(Debug)]
pub struct Declared {
    real: PathBuf,
    root: PathBuf,
    starts: Vec<String>,
    tasks: Vec<Covered>,
    reach: Vec<Vec<usize>>,
}

#[derive(Debug)]
struct Covered {
    inputs: BTreeSet<String>,
    folder: String,
    outputs: Option<Matcher>,
    declared: Option<Vec<String>>,
    made: Vec<String>,
    skip: Vec<String>,
    package: String,
    checked: bool,
}

impl Declared {
    #[must_use]
    pub fn new(workspace: &Workspace, plan: &Plan, tasks: &[Planned]) -> Self {
        let root = &workspace.root;
        let mut reach: Vec<Vec<usize>> = Vec::with_capacity(plan.tasks.len());
        for place in 0..plan.tasks.len() {
            let mut found = vec![place];
            let mut stack = plan.tasks[place].waits_for.clone();
            while let Some(next) = stack.pop() {
                if !found.contains(&next) {
                    found.push(next);
                    stack.extend(&plan.tasks[next].waits_for);
                }
            }
            reach.push(found);
        }
        Self {
            real: root.clone(),
            root: fs::canonicalize(root).unwrap_or_else(|_| root.clone()),
            starts: INSTALL_FILES
                .iter()
                .chain(workspace.package_manager.lockfiles())
                .chain(&PLUG_AND_PLAY)
                .map(|file| (*file).to_owned())
                .collect(),
            tasks: plan
                .tasks
                .iter()
                .zip(tasks)
                .map(|(task, planned)| Covered {
                    inputs: planned
                        .inputs()
                        .map_or_default(|inputs| inputs.files.keys().cloned().collect()),
                    folder: planned.folder.clone(),
                    outputs: planned
                        .declared
                        .as_ref()
                        .and_then(|globs| Matcher::new(globs.iter().map(String::as_str)).ok()),
                    declared: planned.declared.clone(),
                    made: task
                        .config
                        .outputs_from_root(task.folder.as_str())
                        .unwrap_or_else(|| match axle_paths::prefix(&planned.folder) {
                            "" => vec!["**".to_owned()],
                            folder => vec![format!("{folder}/**")],
                        }),
                    skip: planned.skip.clone(),
                    package: task.folder.join(MANIFEST),
                    checked: planned.inputs().is_some(),
                })
                .collect(),
            reach,
        }
    }

    fn covers(&self, place: usize, file: &str) -> bool {
        self.reach[place].iter().any(|&other| {
            let task = &self.tasks[other];
            if task.inputs.contains(file) {
                return true;
            }
            let inside = if task.folder == "." {
                Some(file)
            } else {
                file.strip_prefix(&task.folder)
                    .and_then(|rest| rest.strip_prefix('/'))
            };
            match (inside, &task.outputs) {
                (Some(path), Some(outputs)) => outputs.matches(path),
                (Some(_), None) => other != place,
                (None, _) => false,
            }
        })
    }

    fn copied(&self, place: usize) -> io::Result<BTreeSet<String>> {
        let mut files: BTreeSet<String> = self.starts.iter().cloned().collect();
        for &other in &self.reach[place] {
            let task = &self.tasks[other];
            files.extend(task.inputs.iter().cloned());
            files.insert(task.package.clone());
            if other != place {
                files
                    .extend(axle_hash::produced(&self.real, &task.made).map_err(io::Error::other)?);
            }
        }
        Ok(files)
    }

    fn snapshot(&self, root: &Path, place: usize) -> io::Result<Snapshot> {
        let task = &self.tasks[place];
        axle_cache::snapshot(Watch {
            root,
            folder: &task.folder,
            skip: &task.skip,
            outputs: task.declared.as_deref().unwrap_or_default(),
        })
        .map_err(io::Error::other)
    }

    fn made(
        &self,
        place: usize,
        before: &Snapshot,
        after: &Snapshot,
    ) -> io::Result<BTreeSet<String>> {
        let task = &self.tasks[place];
        let declared: Option<Vec<&str>> = task
            .declared
            .as_ref()
            .map(|globs| globs.iter().map(String::as_str).collect());
        let outputs = axle_cache::outputs(
            &task.folder,
            declared.as_deref(),
            &task.inputs,
            before,
            after,
        )
        .map_err(io::Error::other)?;
        Ok(outputs.files.into_keys().collect())
    }
}

impl axle_run::Inputs for Declared {
    fn undeclared(&self, place: usize, read: &BTreeSet<PathBuf>, since: SystemTime) -> Vec<String> {
        if !self.tasks[place].checked {
            return Vec::new();
        }
        read.iter()
            .filter_map(|path| {
                let inside = path.strip_prefix(&self.root).ok()?;
                let file = RelativePath::new(inside);
                let file = file.as_str();
                if file
                    .split('/')
                    .any(|part| axle_paths::skipped(part.as_ref()))
                    || self.covers(place, file)
                    || fs::metadata(path)
                        .and_then(|found| found.modified())
                        .is_ok_and(|modified| modified >= since)
                {
                    return None;
                }
                Some(file.to_owned())
            })
            .collect()
    }

    fn trial(&self, place: usize) -> Option<Box<dyn axle_run::Trial + '_>> {
        self.tasks[place].checked.then(|| {
            Box::new(Tried {
                declared: self,
                place,
                before: self.snapshot(&self.real, place),
                real: BTreeSet::new(),
                sandbox: None,
            }) as Box<dyn axle_run::Trial>
        })
    }
}

struct Tried<'a> {
    declared: &'a Declared,
    place: usize,
    before: io::Result<Snapshot>,
    real: BTreeSet<String>,
    sandbox: Option<(Sandbox, Snapshot)>,
}

impl axle_run::Trial for Tried<'_> {
    fn copy(&mut self) -> io::Result<PathBuf> {
        let (declared, place) = (self.declared, self.place);
        let before = self
            .before
            .as_ref()
            .map_err(|error| io::Error::new(error.kind(), error.to_string()))?;
        let after = declared.snapshot(&declared.real, place)?;
        self.real = declared.made(place, before, &after)?;
        let sandbox = Sandbox::new(&declared.real, &declared.copied(place)?)?;
        let start = declared.snapshot(sandbox.root(), place)?;
        let root = sandbox.root().to_path_buf();
        self.sandbox = Some((sandbox, start));
        Ok(root)
    }

    fn differences(&mut self) -> io::Result<Vec<String>> {
        let Some((sandbox, start)) = &self.sandbox else {
            return Ok(Vec::new());
        };
        let end = self.declared.snapshot(sandbox.root(), self.place)?;
        let made = self.declared.made(self.place, start, &end)?;
        Ok(self
            .real
            .union(&made)
            .filter(|file| !sandbox.same(file))
            .cloned()
            .collect())
    }
}

#[must_use]
pub fn counted(root: &Path, written: &Path) -> Option<String> {
    let written = written.canonicalize().ok()?;
    let root = root.canonicalize().ok()?;
    let relative = RelativePath::new(written.strip_prefix(&root).ok()?);
    let path = relative.as_str();
    if path.split('/').next() == Some(KEPT) {
        return None;
    }
    let ignored = axle_scm::run(&root, &["check-ignore", "--quiet", "--", path]).ok()?;
    (ignored.status.code() == Some(1)).then(|| path.to_owned())
}
