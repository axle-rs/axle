use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Mistake {
        generator: String,
        file: String,
        reason: String,
    },
    Outside {
        generator: String,
        file: String,
    },
    Missing {
        generator: String,
        variable: String,
    },
    Invalid {
        generator: String,
        variable: String,
        value: String,
        reason: String,
    },
    Failed {
        generator: String,
        reason: String,
        output: String,
    },
}

impl Error {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Mistake { .. } | Self::Outside { .. } => "generator-has-a-mistake",
            Self::Missing { .. } => "generator-variable-missing",
            Self::Invalid { .. } => "generator-variable-invalid",
            Self::Failed { .. } => "generator-failed",
        }
    }

    #[must_use]
    pub fn hint(&self) -> String {
        match self {
            Self::Mistake { .. } => "Fix the generator, then run axle generate again.".to_owned(),
            Self::Outside { .. } => {
                "Check the generator's destination and the values given to it: every file it writes has to be inside the repository and outside .git, with no name such as aux or con, or ending in a dot or space.".to_owned()
            }
            Self::Missing { variable, .. } => format!(
                "Give it with --set {variable}=<value>, or run axle generate in a terminal to be asked for it."
            ),
            Self::Invalid { variable, .. } => {
                format!("Give another value with --set {variable}=<value>.")
            }
            Self::Failed { output, .. } if !output.is_empty() => format!("It printed:\n{output}"),
            Self::Failed { .. } => {
                "Check the generator's script and that Node.js is installed, then run axle generate again.".to_owned()
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mistake {
                generator,
                file,
                reason,
            } => write!(
                formatter,
                "generator {generator} has a mistake in {file}: {reason}"
            ),
            Self::Outside { generator, file } => write!(
                formatter,
                "generator {generator} would write {file}, which is outside the repository, in .git, or has a name Windows keeps for itself"
            ),
            Self::Missing {
                generator,
                variable,
            } => write!(
                formatter,
                "generator {generator} needs a value for {variable}"
            ),
            Self::Invalid {
                generator,
                variable,
                value,
                reason,
            } => write!(
                formatter,
                "{value:?} can't be {variable} for generator {generator}: {reason}"
            ),
            Self::Failed {
                generator, reason, ..
            } => write!(formatter, "generator {generator} failed: {reason}"),
        }
    }
}

impl std::error::Error for Error {}
