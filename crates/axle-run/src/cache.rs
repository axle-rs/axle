use std::fmt;
use std::time::Duration;

use serde::Serialize;

use super::event::{CacheSource, Stream};

pub trait Cache: Send + Sync + fmt::Debug {
    fn hash(&self, place: usize) -> Option<String>;

    fn exclusive(&self, place: usize) -> bool;

    fn check(&self, place: usize) -> Checked;

    fn store(&self, place: usize, log: &[Line], duration: Duration) -> Saved;
}

#[derive(Debug)]
pub enum Checked {
    Hit {
        log: Vec<Line>,
        saved: Duration,
        source: CacheSource,
    },
    Miss(Option<Notice>),
    Off,
}

#[derive(Debug, Default)]
pub struct Saved {
    pub stored: Option<Stored>,
    pub notice: Option<Notice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stored {
    pub remote: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub stream: Stream,
    pub text: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Notice {
    pub code: &'static str,
    pub message: String,
    pub hint: String,
}

impl Notice {
    pub fn new(code: &'static str, message: &impl ToString, hint: impl Into<String>) -> Self {
        Self {
            code,
            message: message.to_string(),
            hint: hint.into(),
        }
    }
}
