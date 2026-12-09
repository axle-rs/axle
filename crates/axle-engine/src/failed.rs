use axle_run::Notice;

#[derive(Debug)]
pub struct Failed {
    pub code: &'static str,
    pub message: String,
    pub hint: String,
}

impl Failed {
    pub fn new(code: &'static str, message: &impl ToString, hint: impl Into<String>) -> Self {
        Self {
            code,
            message: message.to_string(),
            hint: hint.into(),
        }
    }
}

impl From<Failed> for Notice {
    fn from(failed: Failed) -> Self {
        Self {
            code: failed.code,
            message: failed.message,
            hint: failed.hint,
        }
    }
}

macro_rules! explained {
    ($($error:ty),+) => {
        $(
            impl From<$error> for Failed {
                fn from(error: $error) -> Self {
                    Self::new(error.code(), &error, error.hint())
                }
            }
        )+
    };
}

explained!(
    axle_cache::Error,
    axle_config::Error,
    axle_generate::Error,
    axle_hash::Error,
    axle_plugin::Error,
    axle_repository::Error,
    axle_run::MissingPackageManager,
    axle_scm::Error,
    axle_task_graph::Error
);
