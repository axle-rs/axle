use std::fmt;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    NotFound {
        plugin: String,
        folder: String,
    },
    BadManifest {
        plugin: String,
        reason: String,
    },
    CouldNotStart {
        plugin: String,
        command: String,
        reason: String,
    },
    Stopped {
        plugin: String,
        doing: String,
        output: String,
    },
    TimedOut {
        plugin: String,
        doing: String,
        seconds: u64,
        output: String,
    },
    BadAnswer {
        plugin: String,
        doing: String,
        reason: String,
    },
    Refused {
        plugin: String,
        doing: String,
        message: String,
    },
    Protocol {
        plugin: String,
        version: u32,
    },
    Download {
        plugin: String,
        url: String,
        reason: String,
    },
    Unpack {
        plugin: String,
        reason: String,
    },
    NoHash {
        plugin: String,
    },
    WrongHash {
        plugin: String,
        expected: String,
        found: String,
    },
}

impl Error {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::NotFound { .. } => "plugin-not-found",
            Self::BadManifest { .. } => "plugin-manifest-has-a-mistake",
            Self::CouldNotStart { .. } => "plugin-could-not-start",
            Self::Stopped { .. } => "plugin-stopped",
            Self::TimedOut { .. } => "plugin-timed-out",
            Self::BadAnswer { .. } => "plugin-answer-has-a-mistake",
            Self::Refused { .. } => "plugin-failed",
            Self::Protocol { .. } => "plugin-protocol-unsupported",
            Self::Download { .. } => "plugin-download-failed",
            Self::Unpack { .. } => "plugin-could-not-be-unpacked",
            Self::NoHash { .. } => "plugin-needs-a-hash",
            Self::WrongHash { .. } => "plugin-hash-mismatch",
        }
    }

    #[must_use]
    pub fn hint(&self) -> String {
        match self {
            Self::NotFound { .. } => {
                "Check the source of the plugin under [plugins] in axle.toml.".to_owned()
            }
            Self::BadManifest { .. } | Self::BadAnswer { .. } => {
                "Update the plugin, or tell its authors.".to_owned()
            }
            Self::Refused { plugin, .. } => format!(
                "Check the settings under [plugins.{plugin}] in axle.toml. If they're right, update the plugin, or tell its authors."
            ),
            Self::CouldNotStart { command, .. } => {
                format!("Check that {command} is installed and on the PATH.")
            }
            Self::Stopped { output, .. } | Self::TimedOut { output, .. } if !output.is_empty() => {
                format!("It printed:\n{output}")
            }
            Self::Stopped { .. } => "Update the plugin, or tell its authors.".to_owned(),
            Self::TimedOut { .. } => {
                "Raise timeout under the plugin in axle.toml if it needs longer.".to_owned()
            }
            Self::Protocol { .. } => {
                "Update Axle, or use a version of the plugin for this Axle.".to_owned()
            }
            Self::Download { .. } => {
                "Check the network and the plugin's source under [plugins] in axle.toml, then run axle again.".to_owned()
            }
            Self::Unpack { .. } => {
                "Check that the source is a .tar.gz of the plugin's folder, with its axle-plugin.toml.".to_owned()
            }
            Self::NoHash { plugin } => format!(
                "Run axle add again with the plugin's source to record its hash, or add hash under [plugins.{plugin}] in axle.toml."
            ),
            Self::WrongHash { .. } => {
                "If you changed the plugin's source on purpose, run axle add again to record the new hash. Otherwise someone changed what the source serves: don't run it.".to_owned()
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { plugin, folder } => write!(
                f,
                "the plugin {plugin} isn't in {folder}: there is no axle-plugin.toml there"
            ),
            Self::BadManifest { plugin, reason } => {
                write!(
                    f,
                    "the axle-plugin.toml of the plugin {plugin} has a mistake: {reason}"
                )
            }
            Self::CouldNotStart {
                plugin,
                command,
                reason,
            } => write!(f, "the plugin {plugin} couldn't start {command}: {reason}"),
            Self::Stopped { plugin, doing, .. } => {
                write!(f, "the plugin {plugin} stopped while {doing}")
            }
            Self::TimedOut {
                plugin,
                doing,
                seconds,
                ..
            } => write!(
                f,
                "the plugin {plugin} took longer than {seconds}s while {doing}, so Axle stopped it"
            ),
            Self::BadAnswer {
                plugin,
                doing,
                reason,
            } => write!(
                f,
                "the plugin {plugin} answered with a mistake while {doing}: {reason}"
            ),
            Self::Refused {
                plugin,
                doing,
                message,
            } => write!(f, "the plugin {plugin} failed while {doing}: {message}"),
            Self::Protocol { plugin, version } => write!(
                f,
                "the plugin {plugin} speaks version {version} of the plugin protocol, which this Axle doesn't know"
            ),
            Self::Download {
                plugin,
                url,
                reason,
            } => write!(
                f,
                "couldn't download the plugin {plugin} from {url}: {reason}"
            ),
            Self::Unpack { plugin, reason } => {
                write!(f, "couldn't unpack the plugin {plugin}: {reason}")
            }
            Self::NoHash { plugin } => write!(
                f,
                "the plugin {plugin} is downloaded, so it needs a hash in axle.toml to check it against, written as sha256- and 64 lowercase hex digits"
            ),
            Self::WrongHash {
                plugin,
                expected,
                found,
            } => write!(
                f,
                "the plugin {plugin} that Axle downloaded has the hash {found}, but axle.toml expects {expected}, so Axle didn't run it"
            ),
        }
    }
}

impl std::error::Error for Error {}
