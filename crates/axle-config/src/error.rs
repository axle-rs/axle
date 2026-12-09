use std::fmt;

pub(crate) const INPUT: &str = "input";

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Read {
        file: String,
        reason: String,
    },
    Parse {
        file: String,
        line: usize,
        column: usize,
        reason: String,
    },
    InvalidGlob {
        key: &'static str,
        file: String,
        line: usize,
        column: usize,
        pattern: String,
        reason: String,
    },
    MissingPreset {
        name: String,
        file: String,
        line: usize,
    },
    PresetLoop {
        chain: Vec<String>,
    },
    Outdated {
        file: String,
        line: usize,
        column: usize,
        old: &'static str,
        new: &'static str,
    },
    Plugin {
        plugin: String,
        project: String,
        task: String,
        reason: String,
    },
}

impl Error {
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Read { .. } => "could-not-read",
            Self::Parse { .. } => "file-has-a-mistake",
            Self::InvalidGlob { key: INPUT, .. } => "invalid-input-pattern",
            Self::InvalidGlob { .. } => "invalid-output-pattern",
            Self::MissingPreset { .. } => "preset-not-installed",
            Self::PresetLoop { .. } => "presets-in-a-circle",
            Self::Outdated { .. } => "migration-needed",
            Self::Plugin { .. } => "plugin-answer-has-a-mistake",
        }
    }

    #[must_use]
    pub const fn location(&self) -> Option<(usize, usize)> {
        match self {
            Self::Parse { line, column, .. }
            | Self::InvalidGlob { line, column, .. }
            | Self::Outdated { line, column, .. }
                if *line > 0 =>
            {
                Some((*line, *column))
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn hint(&self) -> String {
        match self {
            Self::Read { file, .. } => format!("Check that {file} can be read, then run axle again."),
            Self::Parse { file, .. } => format!("Fix that line of {file}, then run axle again."),
            Self::InvalidGlob { key: INPUT, .. } => {
                "Write the pattern as a glob, such as src/** or !**/*.test.ts.".to_owned()
            }
            Self::InvalidGlob { .. } => {
                "Write the pattern as a glob, such as dist/** or !dist/**/*.map.".to_owned()
            }
            Self::MissingPreset { name, .. } => format!(
                "Add {name} to the repository's devDependencies and install it with the package manager, or fix the name in extends."
            ),
            Self::PresetLoop { .. } => {
                "Remove one of these extends so the presets no longer build on each other in a circle.".to_owned()
            }
            Self::Plugin { .. } => "Update the plugin, or tell its authors.".to_owned(),
            Self::Outdated { file, .. } if file.split(['/', '\\']).any(|part| part == "node_modules") => {
                format!("{file} comes from a package: update it to a version written for this Axle, or ask its authors to rename the key.")
            }
            Self::Outdated { file, .. } => {
                format!("Run axle migrate to update {file}, or rename the key yourself.")
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { file, reason } => write!(f, "couldn't read {file}: {reason}"),
            Self::Parse {
                file,
                line,
                column,
                reason,
            } if *line > 0 => write!(
                f,
                "{file} has a mistake at line {line}, column {column}: {reason}"
            ),
            Self::Parse { file, reason, .. } => write!(f, "{file} has a mistake: {reason}"),
            Self::InvalidGlob {
                key,
                file,
                line,
                column,
                pattern,
                reason,
            } => write!(
                f,
                "the {key} \"{pattern}\" at line {line}, column {column} of {file} isn't a valid pattern: {reason}"
            ),
            Self::MissingPreset { name, file, line } => write!(
                f,
                "the preset {name} that {file}:{line} extends isn't installed"
            ),
            Self::PresetLoop { chain } => write!(
                f,
                "presets extend each other in a circle: {}",
                chain.join(" → ")
            ),
            Self::Outdated {
                file,
                line,
                column,
                old,
                new,
            } => write!(
                f,
                "{file} sets {old} at line {line}, column {column}, which is now called {new} at the root"
            ),
            Self::Plugin {
                plugin,
                project,
                task,
                reason,
            } => write!(
                f,
                "the plugin {plugin} gave {project} a task {task} that Axle can't use: {reason}"
            ),
        }
    }
}

impl std::error::Error for Error {}
