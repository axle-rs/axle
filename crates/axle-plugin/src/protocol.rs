use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const PROTOCOL: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    pub name: String,
    pub folder: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct Initialize<'a> {
    pub(crate) protocol: u32,
    pub(crate) axle: &'a str,
    pub(crate) root: &'a str,
    pub(crate) settings: &'a Map<String, Value>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Initialized {
    pub(crate) protocol: u32,
    #[serde(default)]
    pub(crate) capabilities: Vec<String>,
    #[serde(default)]
    pub(crate) watch: Vec<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Migrate<'a> {
    pub(crate) settings: &'a Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Migrated {
    pub settings: Map<String, Value>,
    #[serde(default)]
    pub changes: Vec<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Projects<'a> {
    pub(crate) projects: &'a [Known],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolved {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Discovered {
    pub name: String,
    pub folder: String,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub lockfile: Vec<Resolved>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inferred {
    pub project: String,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub settings: Map<String, Value>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct DiscoverAnswer {
    pub(crate) projects: Vec<Discovered>,
    #[serde(default)]
    pub(crate) lockfiles: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct TasksAnswer {
    pub(crate) tasks: Vec<Inferred>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dependency {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct DependenciesAnswer {
    pub(crate) dependencies: Vec<Dependency>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Before<'a> {
    pub(crate) tasks: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outcome {
    pub task: String,
    pub status: String,
    #[serde(rename = "durationMs")]
    pub duration_ms: u64,
}

#[derive(Debug, Serialize)]
pub(crate) struct After<'a> {
    pub(crate) tasks: &'a [String],
    pub(crate) status: &'a str,
    pub(crate) results: &'a [Outcome],
}

#[derive(Debug, Deserialize)]
pub(crate) struct Finished {
    #[serde(default)]
    pub(crate) files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Answers {
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub projects: Vec<Discovered>,
    #[serde(default)]
    pub tasks: Vec<Inferred>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    #[serde(default)]
    pub lockfiles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Described {
    pub name: String,
    pub folder: String,
    pub kind: String,
    pub tags: Vec<String>,
    pub dependencies: Vec<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Repository<'a> {
    pub(crate) projects: &'a [Described],
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Written {
    pub path: String,
    pub contents: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SyncAnswer {
    pub(crate) files: Vec<Written>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Upgraded {
    #[serde(default)]
    pub files: Vec<Written>,
    #[serde(default)]
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    #[default]
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Violation {
    pub rule: String,
    pub message: String,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub line: Option<usize>,
    #[serde(default)]
    pub severity: Severity,
    #[serde(default)]
    pub hint: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CheckAnswer {
    pub(crate) violations: Vec<Violation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Publishing {
    pub name: String,
    pub version: String,
    pub folder: String,
    pub private: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Publish<'a> {
    pub(crate) packages: &'a [Publishing],
    pub(crate) dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Published {
    #[serde(default)]
    pub published: Vec<String>,
}

impl Initialized {
    pub(crate) fn can(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|found| found == capability)
    }
}
