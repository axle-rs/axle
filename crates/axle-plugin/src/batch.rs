use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::connection::Connection;
use crate::error::Error;
use crate::{Plugin, manifest, started};

pub const BATCH: &str = "batch";

#[derive(Debug, Serialize)]
struct Run<'a, T> {
    tasks: &'a [T],
}

#[derive(Debug, Deserialize)]
struct Ran {
    results: Vec<Exited>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Exited {
    task: String,
    exit_code: i32,
}

#[derive(Debug, Deserialize)]
struct Printed {
    task: String,
    stream: String,
    line: String,
}

#[derive(Debug)]
pub struct Batch {
    plugin: Plugin,
    root: PathBuf,
    idle: Mutex<Vec<Connection>>,
}

impl Batch {
    #[must_use]
    pub const fn new(plugin: Plugin, root: PathBuf) -> Self {
        Self {
            plugin,
            root,
            idle: Mutex::new(Vec::new()),
        }
    }

    pub fn run<T: Serialize>(
        &self,
        jobs: &[T],
        names: &[&str],
        output: &mut dyn FnMut(usize, bool, String),
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<i32>, Error> {
        let free = self
            .idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop();
        let mut open = if let Some(open) = free {
            open
        } else {
            let (manifest, _) = manifest(&self.plugin)?;
            started(&self.plugin, &manifest, &self.root)?.0
        };
        let positions: BTreeMap<&str, usize> = names
            .iter()
            .enumerate()
            .map(|(position, name)| (*name, position))
            .collect();
        let ran: Ran = open.exchange(
            "run",
            Run { tasks: jobs },
            "running a batch of tasks",
            None,
            &mut |method, params| {
                if method == "output"
                    && let Ok(printed) = serde_json::from_value::<Printed>(params)
                    && let Some(&position) = positions.get(printed.task.as_str())
                {
                    output(position, printed.stream == "stderr", printed.line);
                }
            },
            stopped,
        )?;
        let mut codes = vec![None; names.len()];
        for exited in ran.results {
            if let Some(&position) = positions.get(exited.task.as_str()) {
                codes[position] = Some(exited.exit_code);
            }
        }
        let codes = codes
            .into_iter()
            .zip(names)
            .map(|(code, name)| {
                code.ok_or_else(|| Error::BadAnswer {
                    plugin: self.plugin.name.clone(),
                    doing: "running a batch of tasks".to_owned(),
                    reason: format!("it gave no exit code for {name}"),
                })
            })
            .collect::<Result<Vec<i32>, Error>>()?;
        self.idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(open);
        Ok(codes)
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        let idle = std::mem::take(self.idle.get_mut().unwrap_or_else(PoisonError::into_inner));
        for open in idle {
            open.shutdown();
        }
    }
}
