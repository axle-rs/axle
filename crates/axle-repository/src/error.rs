use std::fmt;
use std::path::PathBuf;

#[derive(Debug)]
pub enum Error {
    NoRepository {
        start: PathBuf,
    },
    Read {
        file: Option<String>,
        reason: String,
    },
    Parse {
        file: String,
        line: usize,
        column: usize,
        reason: String,
    },
    InvalidGlob {
        file: &'static str,
        pattern: String,
        reason: String,
    },
    TooComplex {
        file: &'static str,
        reason: String,
    },
    MissingName {
        file: String,
    },
    DuplicateName {
        name: String,
        first: String,
        second: String,
    },
    UnknownDependency {
        name: String,
        file: String,
        closest: Option<String>,
    },
}

impl Error {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::NoRepository { .. } => "no-package-json-found",
            Self::Read { .. } => "could-not-read",
            Self::Parse { .. } => "file-has-a-mistake",
            Self::InvalidGlob { .. } => "invalid-pattern",
            Self::TooComplex { .. } => "patterns-too-complex",
            Self::MissingName { .. } => "package-has-no-name",
            Self::DuplicateName { .. } => "duplicate-package-name",
            Self::UnknownDependency { .. } => "unknown-implicit-dependency",
        }
    }

    #[must_use]
    pub fn file(&self) -> Option<String> {
        match self {
            Self::NoRepository { start } => Some(start.display().to_string()),
            Self::Read { file, .. } => file.clone(),
            Self::Parse { file, .. }
            | Self::MissingName { file }
            | Self::UnknownDependency { file, .. } => Some(file.clone()),
            Self::InvalidGlob { file, .. } | Self::TooComplex { file, .. } => {
                Some((*file).to_owned())
            }
            Self::DuplicateName { second, .. } => Some(second.clone()),
        }
    }

    #[must_use]
    pub const fn location(&self) -> Option<(usize, usize)> {
        match self {
            Self::Parse { line, column, .. } if *line > 0 => Some((*line, *column)),
            _ => None,
        }
    }

    #[must_use]
    pub fn hint(&self) -> String {
        match self {
            Self::NoRepository { .. } => {
                "Run axle inside a repository: a folder that has a package.json or an axle.toml, or any folder below it."
            }
            Self::Read { .. } => {
                "Check that the file exists and that you have permission to open it."
            }
            Self::Parse { .. } => "Fix the mistake at that spot, then run axle again.",
            Self::InvalidGlob { .. } => {
                "Fix the pattern, then run axle again. Use * for one folder level and ** for any number."
            }
            Self::TooComplex { .. } => {
                "Use fewer or simpler patterns, for example one ** pattern instead of many similar ones, then run axle again."
            }
            Self::MissingName { .. } => {
                "Add a \"name\" to that package.json, or change the workspace patterns so its folder isn't included."
            }
            Self::DuplicateName { .. } => {
                "Rename one of the two so every name is unique."
            }
            Self::UnknownDependency {
                closest: Some(closest),
                ..
            } => return format!("Did you mean {closest}?"),
            Self::UnknownDependency { .. } => {
                "Run axle list to see every package and project."
            }
        }
        .to_owned()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRepository { start } => write!(
                f,
                "no package.json or axle.toml found in {} or any folder above it",
                start.display()
            ),
            Self::Read {
                file: Some(file),
                reason,
            } => write!(f, "couldn't read {file}: {reason}"),
            Self::Read { file: None, reason } => {
                write!(f, "couldn't read the current folder: {reason}")
            }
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
                file,
                pattern,
                reason,
            } => write!(
                f,
                "the pattern \"{pattern}\" in {file} isn't a valid pattern: {reason}"
            ),
            Self::TooComplex { file, reason } => write!(
                f,
                "the patterns in {file} are too complex to match together: {reason}"
            ),
            Self::MissingName { file } => write!(f, "{file} has no \"name\""),
            Self::DuplicateName {
                name,
                first,
                second,
            } => {
                let kind = if [first, second]
                    .iter()
                    .all(|file| file.ends_with(super::manifest::FILE))
                {
                    "packages"
                } else {
                    "projects"
                };
                write!(f, "two {kind} are both named {name}: {first} and {second}")
            }
            Self::UnknownDependency { name, file, .. } => write!(
                f,
                "implicitDependencies in {file} names {name}, which isn't a package or project in this repository"
            ),
        }
    }
}

impl std::error::Error for Error {}
