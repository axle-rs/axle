use std::fmt;

#[derive(Debug)]
pub enum Error {
    Git(axle_scm::Error),
    Read { file: String, reason: String },
}

impl Error {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Git(error) => error.code(),
            Self::Read { .. } => "file-not-hashed",
        }
    }

    #[must_use]
    pub fn hint(&self) -> String {
        match self {
            Self::Git(error) => error.hint(),
            Self::Read { .. } => {
                "Check that the file exists and can be read, then run axle again.".to_owned()
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Git(error) => error.fmt(f),
            Self::Read { file, reason } => {
                write!(f, "Axle couldn't read {file} to hash it: {reason}")
            }
        }
    }
}

impl std::error::Error for Error {}
