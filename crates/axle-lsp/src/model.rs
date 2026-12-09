use std::path::{Path, PathBuf};

use axle_config::{FileKind, Warning};
use axle_engine::Failed;
use axle_engine::repository::Plugins;
use axle_query::Location;
use axle_repository::PackageKind;

const MANIFEST: &str = "package.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Task {
    pub(crate) name: String,
    pub(crate) command: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) defined_at: Option<Location>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Project {
    pub(crate) name: String,
    pub(crate) folder: String,
    pub(crate) kind: PackageKind,
    pub(crate) dependencies: Vec<String>,
    pub(crate) tasks: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Skipped {
    pub(crate) plugin: String,
    pub(crate) message: String,
}

#[derive(Debug, Default)]
pub(crate) struct Model {
    pub(crate) root: PathBuf,
    pub(crate) projects: Vec<Project>,
    pub(crate) skipped: Vec<Skipped>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found<'a> {
    pub(crate) project: &'a Project,
    pub(crate) task: &'a Task,
}

impl Project {
    pub(crate) fn manifest(&self) -> Location {
        let name = match self.kind {
            PackageKind::Project | PackageKind::Plugin => axle_config::FILE,
            PackageKind::Package => MANIFEST,
        };
        Location {
            file: match self.folder.as_str() {
                "" | "." => name.to_owned(),
                folder => format!("{folder}/{name}"),
            },
            line: 1,
        }
    }
}

fn named<'a>(project: &'a Project, name: &str) -> Option<Found<'a>> {
    project
        .tasks
        .iter()
        .find(|task| task.name == name)
        .map(|task| Found { project, task })
}

impl Model {
    pub(crate) fn load(start: &Path) -> Result<Self, Failed> {
        let mut workspace = axle_repository::discover(start).map_err(Failed::from)?;
        let config = axle_engine::repository::configure(&mut workspace, Plugins::Optional)?;
        let repository = axle_query::repository(&workspace, &config);
        let projects = repository
            .packages
            .into_iter()
            .map(|project| Project {
                name: project.name.to_owned(),
                folder: project.path.as_str().to_owned(),
                kind: project.kind,
                dependencies: project.dependencies.to_vec(),
                tasks: project
                    .tasks
                    .into_iter()
                    .map(|task| Task {
                        name: task.name,
                        command: task.command,
                        description: task.description,
                        defined_at: task.defined_at,
                    })
                    .collect(),
            })
            .collect();
        let skipped = config
            .warnings
            .iter()
            .filter_map(|warning| match warning {
                Warning::PluginSkipped { plugin, .. } => Some(Skipped {
                    plugin: plugin.clone(),
                    message: warning.to_string(),
                }),
                _ => None,
            })
            .collect();
        Ok(Self {
            root: workspace.root,
            projects,
            skipped,
        })
    }

    pub(crate) fn kind(&self, file: &str) -> FileKind {
        let folder = file
            .strip_suffix(axle_config::FILE)
            .map(|folder| folder.trim_end_matches('/'));
        match folder {
            Some("") => FileKind::Root,
            Some(folder) => self
                .projects
                .iter()
                .find(|project| project.folder == folder)
                .map_or(FileKind::Other, |project| match project.kind {
                    PackageKind::Project => FileKind::Project,
                    PackageKind::Package | PackageKind::Plugin => FileKind::Package,
                }),
            None => FileKind::Other,
        }
    }

    pub(crate) fn owner(&self, file: &str) -> Option<&Project> {
        let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
        self.projects
            .iter()
            .find(|project| project.folder == folder)
    }

    pub(crate) fn package(&self, name: &str) -> Option<&Project> {
        self.projects.iter().find(|project| project.name == name)
    }

    pub(crate) fn task_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .projects
            .iter()
            .flat_map(|project| project.tasks.iter().map(|task| task.name.as_str()))
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    pub(crate) fn tasks(&self, file: &str, reference: &str) -> Vec<Found<'_>> {
        let everywhere = |name: &str| -> Vec<Found<'_>> {
            self.projects
                .iter()
                .filter_map(|project| named(project, name))
                .collect()
        };
        if let Some((package, name)) = reference.split_once('#') {
            return self
                .package(package)
                .and_then(|project| named(project, name))
                .into_iter()
                .collect();
        }
        let owner = if self.kind(file) == FileKind::Root {
            None
        } else {
            self.owner(file)
        };
        match (reference.strip_prefix('^'), owner) {
            (Some(name), Some(owner)) => owner
                .dependencies
                .iter()
                .filter_map(|dependency| self.package(dependency))
                .filter_map(|project| named(project, name))
                .collect(),
            (None, Some(owner)) => named(owner, reference).into_iter().collect(),
            (Some(name), None) => everywhere(name),
            (None, None) => everywhere(reference),
        }
    }
}
