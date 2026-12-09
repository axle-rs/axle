use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum Error {
    Folder { folder: PathBuf, reason: String },
    Damaged { hash: String, reason: String },
    TooLarge { hash: String },
    Restore { file: String, reason: String },
    Read { file: String, reason: String },
}

impl Error {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Folder { .. } => "cache-folder-unusable",
            Self::Damaged { .. } => "cache-entry-damaged",
            Self::TooLarge { .. } => "cache-entry-too-large",
            Self::Restore { .. } => "output-not-restored",
            Self::Read { .. } => "output-not-stored",
        }
    }

    pub(crate) fn folder(folder: &Path) -> impl Fn(io::Error) -> Self + '_ {
        move |error| Self::Folder {
            folder: folder.to_path_buf(),
            reason: error.to_string(),
        }
    }

    pub(crate) fn read(file: &str) -> impl Fn(io::Error) -> Self + '_ {
        move |error| Self::Read {
            file: file.to_owned(),
            reason: error.to_string(),
        }
    }

    pub(crate) fn restore(file: &str) -> impl Fn(io::Error) -> Self + '_ {
        move |error| Self::Restore {
            file: file.to_owned(),
            reason: error.to_string(),
        }
    }

    #[must_use]
    pub const fn hint(&self) -> &'static str {
        match self {
            Self::Folder { .. } => {
                "Check that the folder can be written, or choose another one with dir under [cache] in axle.toml or with AXLE_CACHE_DIR."
            }
            Self::Damaged { .. } => {
                "Axle removed the damaged entry and ran the task. If this happens often, check the disk."
            }
            Self::TooLarge { .. } => {
                "Axle stopped unpacking it and ran the task. If the task's outputs really are that large, raise maxSize under [cache] in axle.toml; otherwise check who can write to the remote cache."
            }
            Self::Restore { .. } => {
                "Check that the file isn't open in another program and can be written."
            }
            Self::Read { .. } => "Check that the file can be read, then run axle again.",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Folder { folder, reason } => write!(
                f,
                "the cache folder {} can't be used: {reason}",
                folder.display()
            ),
            Self::Damaged { hash, reason } => {
                write!(f, "the cache entry {hash} is damaged: {reason}")
            }
            Self::TooLarge { hash } => {
                write!(
                    f,
                    "the cache entry {hash} unpacks to more than the cache's maxSize"
                )
            }
            Self::Restore { file, reason } => {
                write!(f, "Axle couldn't put back {file} from the cache: {reason}")
            }
            Self::Read { file, reason } => {
                write!(
                    f,
                    "Axle couldn't read {file} to store it in the cache: {reason}"
                )
            }
        }
    }
}

impl std::error::Error for Error {}
