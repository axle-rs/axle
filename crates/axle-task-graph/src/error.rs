use std::fmt;

use super::TaskId;

#[derive(Debug)]
pub enum Error {
    InvalidTask {
        task: String,
    },
    UnknownTask {
        task: String,
        package: Option<String>,
        closest: Option<String>,
    },
    UnknownPackage {
        name: String,
        closest: Option<String>,
    },
    InvalidFilter {
        filter: String,
        reason: String,
    },
    Circle {
        chain: Vec<TaskId>,
    },
    UnknownDependency {
        task: String,
        key: &'static str,
        entry: String,
        from: String,
        closest: Option<String>,
    },
    NeverReady {
        task: TaskId,
        persistent: TaskId,
    },
    OutputsNotDeclared {
        task: TaskId,
        dependency: TaskId,
    },
    UnknownVariant {
        variant: String,
        existing: Vec<String>,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Warning {
    NothingToRun { task: String },
    UnmatchedFilter { filter: String },
}

impl Error {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidTask { .. } => "not-a-task",
            Self::UnknownTask { .. } => "unknown-task",
            Self::UnknownPackage { .. } => "unknown-package",
            Self::InvalidFilter { .. } => "invalid-filter",
            Self::Circle { .. } => "tasks-wait-for-each-other",
            Self::UnknownDependency { .. } => "unknown-dependency",
            Self::NeverReady { .. } => "never-ready",
            Self::OutputsNotDeclared { .. } => "outputs-not-declared",
            Self::UnknownVariant { .. } => "unknown-variant",
        }
    }

    #[must_use]
    pub fn hint(&self) -> String {
        match self {
            Self::UnknownTask {
                closest: Some(closest),
                ..
            }
            | Self::UnknownPackage {
                closest: Some(closest),
                ..
            }
            | Self::UnknownDependency {
                closest: Some(closest),
                ..
            } => format!("Did you mean {closest}?"),
            Self::UnknownTask { .. } | Self::UnknownDependency { .. } => {
                "Run axle list to see every package and its scripts.".to_owned()
            }
            Self::UnknownPackage { .. } => "Run axle list to see every package.".to_owned(),
            Self::InvalidTask { .. } => {
                "Name a script such as build, or one package's script such as web#build.".to_owned()
            }
            Self::InvalidFilter { .. } => {
                "Use a package name such as web, a folder such as ./apps/*, or a Git range such as [main], with ... to add dependencies or dependents.".to_owned()
            }
            Self::Circle { .. } => {
                "Remove one of these dependencies, or move what both packages share into a third one.".to_owned()
            }
            Self::NeverReady { persistent, .. } => format!(
                "Give {persistent} a ready check in axle.toml, such as ready = {{ port = 3000 }}, or list it under with instead of dependsOn if nothing needs to wait for it."
            ),
            Self::OutputsNotDeclared { dependency, .. } => format!(
                "Declare the outputs of {dependency} in axle.toml, such as outputs = [\"dist/**\"], or take ^outputs out of the inputs."
            ),
            Self::UnknownVariant { existing, .. } if existing.is_empty() => {
                "Add the variant under [tasks.<name>.variants] in axle.toml, or leave out --variant.".to_owned()
            }
            Self::UnknownVariant { .. } => {
                "Choose one of these, or add the variant under [tasks.<name>.variants] in axle.toml.".to_owned()
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTask {
                task,
                package: Some(package),
                ..
            } => write!(f, "{package} has no script named {task}"),
            Self::UnknownTask { task, .. } => write!(f, "no package has a script named {task}"),
            Self::UnknownPackage { name, .. } => write!(f, "there is no package named {name}"),
            Self::InvalidTask { task } => write!(f, "\"{task}\" isn't a task"),
            Self::InvalidFilter { filter, reason } => {
                write!(f, "the filter \"{filter}\" isn't valid: {reason}")
            }
            Self::Circle { chain } => {
                let chain: Vec<String> = chain.iter().map(ToString::to_string).collect();
                write!(
                    f,
                    "these tasks wait for each other, so none can start: {}",
                    chain.join(" → ")
                )
            }
            Self::UnknownDependency {
                task,
                key,
                entry,
                from,
                ..
            } => write!(
                f,
                "{key} of {task} at {from} names {entry}, which isn't a task in this repository"
            ),
            Self::NeverReady { task, persistent } => write!(
                f,
                "{task} waits for {persistent}, which runs until stopped and has no ready check, so it would wait forever"
            ),
            Self::OutputsNotDeclared { task, dependency } => write!(
                f,
                "{task} uses ^outputs in its inputs, but {dependency}, which it waits for, doesn't declare its outputs"
            ),
            Self::UnknownVariant { variant, existing } if existing.is_empty() => {
                write!(f, "no selected task has a variant named {variant}")
            }
            Self::UnknownVariant { variant, existing } => write!(
                f,
                "no selected task has a variant named {variant}; the variants are {}",
                existing.join(", ")
            ),
        }
    }
}

impl std::error::Error for Error {}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NothingToRun { task } => write!(
                f,
                "none of the selected packages has a script named {task}, so it runs nothing"
            ),
            Self::UnmatchedFilter { filter } => {
                write!(f, "the filter \"{filter}\" doesn't match any package")
            }
        }
    }
}

impl Warning {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::NothingToRun { .. } => "nothing-to-run",
            Self::UnmatchedFilter { .. } => "filter-matches-nothing",
        }
    }

    #[must_use]
    pub const fn hint(&self) -> &'static str {
        match self {
            Self::NothingToRun { .. } => {
                "Change the filter so it selects the packages that have the script."
            }
            Self::UnmatchedFilter { .. } => {
                "Fix or remove the filter; axle list shows every package and its folder."
            }
        }
    }
}
