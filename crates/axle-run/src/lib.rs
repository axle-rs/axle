mod batch;
mod cache;
mod check;
mod event;
#[cfg(windows)]
mod job;
mod launcher;
mod process;
mod ready;
mod scheduler;
mod terminal;

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axle_config::Continue;
use axle_task_graph::{Plan, TaskId};

pub use batch::{Batcher, Job};
pub use cache::{Cache, Checked, Line, Notice, Saved, Stored};
pub use check::{CheckInputs, Inputs, Reads, Trial};
pub use event::{
    CacheSource, Event, InputProblem, Numbered, Observer, PROTOCOL, Skipped, Status, Stream, schema,
};
pub use launcher::{Launcher, MissingPackageManager, shell};
pub use scheduler::{Control, run};
pub use terminal::{Recorder, Size, history, transcript};

pub const ROOT_VARIABLE: &str = "AXLE_ROOT";
pub const TASKS_VARIABLE: &str = "AXLE_TASKS";

#[derive(Debug)]
pub struct Options {
    pub root: PathBuf,
    pub launcher: Launcher,
    pub concurrency: NonZeroUsize,
    pub continue_mode: Continue,
    pub arguments: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub strict_environment: Option<Vec<Vec<(String, String)>>>,
    pub cache: Option<Arc<dyn Cache>>,
    pub check_inputs: Option<CheckInputs>,
    pub reads: Option<Arc<dyn Reads>>,
    pub terminal: Option<Size>,
    pub inherited_tasks: Vec<String>,
    pub batchers: BTreeMap<String, Arc<dyn Batcher>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Summary {
    pub passed: usize,
    pub cached: usize,
    pub saved: Duration,
    pub failed: usize,
    pub skipped: usize,
    pub duration: Duration,
    pub failures: Vec<Failure>,
    pub interrupted: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub task: TaskId,
    pub exit_code: i32,
}

impl Summary {
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        if self.interrupted {
            130
        } else {
            self.failures.first().map_or(0, |failure| failure.exit_code)
        }
    }
}

#[must_use]
pub fn inherited_tasks(root: &Path, parent_root: Option<&str>, tasks: Option<&str>) -> Vec<String> {
    match (parent_root, tasks) {
        (Some(parent), Some(tasks)) if Path::new(parent) == root => {
            serde_json::from_str(tasks).unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

#[must_use]
pub fn started_by_itself(plan: &Plan, inherited: &[String]) -> Option<TaskId> {
    plan.tasks
        .iter()
        .find(|task| inherited.contains(&task.id.to_string()))
        .map(|task| task.id.clone())
}
