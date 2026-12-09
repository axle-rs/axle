use std::fmt;
use std::path::PathBuf;

use super::Reference;

#[derive(Debug)]
pub enum Error {
    GitMissing,
    NotARepository { folder: PathBuf },
    MissingReference { reference: Reference, shallow: bool },
    NoDefaultBase { shallow: bool },
    Failed { command: String, message: String },
}

impl Error {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::GitMissing => "git-missing",
            Self::NotARepository { .. } => "not-a-git-repository",
            Self::MissingReference { .. } => "no-such-reference",
            Self::NoDefaultBase { .. } => "no-default-base",
            Self::Failed { .. } => "git-failed",
        }
    }

    #[must_use]
    pub fn hint(&self) -> String {
        const FETCH: &str = "This clone has only part of the history. Fetch it all, for example with fetch-depth: 0 in actions/checkout on GitHub Actions.";
        match self {
            Self::GitMissing => {
                "Install Git from https://git-scm.com, then run axle again.".to_owned()
            }
            Self::NotARepository { .. } => {
                "Run axle inside a Git repository, or leave out --affected and Git ranges such as [main]."
                    .to_owned()
            }
            Self::MissingReference { shallow: true, .. }
            | Self::NoDefaultBase { shallow: true } => FETCH.to_owned(),
            Self::MissingReference { reference, .. } => format!(
                "Check the name, or fetch it first, for example with git fetch origin {}.",
                reference
                    .name
                    .strip_prefix("origin/")
                    .unwrap_or(&reference.name)
            ),
            Self::NoDefaultBase { .. } => {
                "Name the branch to compare with, such as --base develop, AXLE_SCM_BASE or base in axle.toml."
                    .to_owned()
            }
            Self::Failed { .. } => {
                "Check that git status works in this repository, then run axle again.".to_owned()
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GitMissing => f.write_str("Git isn't installed"),
            Self::NotARepository { folder } => {
                write!(f, "{} isn't inside a Git repository", folder.display())
            }
            Self::MissingReference { reference, .. } => write!(
                f,
                "there is no branch, tag or commit named {} ({})",
                reference.name, reference.source
            ),
            Self::NoDefaultBase { .. } => f.write_str(
                "there is no main or master branch, locally or on origin, to compare with",
            ),
            Self::Failed { command, message } => write!(f, "{command} failed: {message}"),
        }
    }
}

impl std::error::Error for Error {}
