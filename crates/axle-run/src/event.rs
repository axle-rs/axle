use std::time::Duration;

use schemars::JsonSchema;
use serde::{Serialize, Serializer};

pub const PROTOCOL: u32 = 1;

pub trait Observer {
    fn event(&mut self, event: &Event);

    fn idle(&mut self) {}
}

impl<F: FnMut(&Event)> Observer for F {
    fn event(&mut self, event: &Event) {
        self(event);
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(
    tag = "event",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    WatchChange {
        files: Vec<String>,
    },
    RunStarted {
        protocol: u32,
        tasks: usize,
        concurrency: usize,
    },
    TaskStarted {
        #[serde(skip)]
        place: usize,
        #[serde(skip)]
        at: Duration,
        task: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        hash: Option<String>,
    },
    TaskReady {
        #[serde(skip)]
        place: usize,
        task: String,
    },
    TaskRestarted {
        #[serde(skip)]
        place: usize,
        task: String,
    },
    CacheHit {
        #[serde(skip)]
        place: usize,
        task: String,
        hash: String,
        #[serde(rename = "savedMs", serialize_with = "milliseconds")]
        #[schemars(with = "u64")]
        saved: Duration,
        source: CacheSource,
    },
    CacheStored {
        #[serde(skip)]
        place: usize,
        task: String,
        hash: String,
        remote: bool,
    },
    Warning {
        #[serde(skip_serializing_if = "Option::is_none")]
        task: Option<String>,
        code: &'static str,
        message: String,
        hint: String,
    },
    InputWarning {
        #[serde(skip)]
        place: usize,
        task: String,
        reason: InputProblem,
        #[serde(skip_serializing_if = "Option::is_none")]
        file: Option<String>,
    },
    Output {
        #[serde(skip)]
        place: usize,
        task: String,
        stream: Stream,
        #[serde(serialize_with = "text")]
        #[schemars(with = "String")]
        line: Vec<u8>,
    },
    TaskFinished {
        #[serde(skip)]
        place: usize,
        #[serde(skip)]
        at: Duration,
        task: String,
        status: Status,
        exit_code: Option<i32>,
        #[serde(rename = "durationMs", serialize_with = "milliseconds")]
        #[schemars(with = "u64")]
        duration: Duration,
    },
    TaskSkipped {
        #[serde(skip)]
        place: usize,
        task: String,
        reason: Skipped,
    },
    Error {
        code: &'static str,
        message: String,
        hint: String,
    },
    RunFinished {
        passed: usize,
        cached: usize,
        failed: usize,
        skipped: usize,
        #[serde(rename = "durationMs", serialize_with = "milliseconds")]
        #[schemars(with = "u64")]
        duration: Duration,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum InputProblem {
    Read,
    Failed,
    Differs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Skipped {
    DependencyFailed,
    Stopped,
}

impl Status {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Cached => "cached",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Stream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum CacheSource {
    Local,
    Remote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Passed,
    Cached,
    Failed,
    Stopped,
}

fn text<S: Serializer>(line: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&String::from_utf8_lossy(line))
}

fn milliseconds<S: Serializer>(duration: &Duration, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_u128(duration.as_millis())
}

#[derive(Debug, Serialize, JsonSchema)]
#[schemars(title = "An event that axle run --json and axle watch --json print")]
pub struct Numbered<'a> {
    pub run: u32,
    #[serde(flatten)]
    pub event: &'a Event,
}

#[must_use]
pub fn schema() -> serde_json::Value {
    schemars::generate::SchemaSettings::draft07()
        .into_generator()
        .into_root_schema_for::<Numbered<'static>>()
        .to_value()
}
