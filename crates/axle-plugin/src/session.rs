use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};

use crate::connection::Connection;
use crate::error::Error;
use crate::protocol::{After, Before, Finished, Outcome};
use crate::{Plugin, manifest, started};

pub const REPORT: &str = "report";
pub const HOOKS: &str = "hooks";

#[derive(Debug)]
pub struct Session {
    name: String,
    connection: Connection,
    reports: bool,
    hooks: bool,
}

impl Session {
    pub fn start(plugin: &Plugin, root: &Path) -> Result<Self, Error> {
        let (manifest, _) = manifest(plugin)?;
        let (connection, initialized) = started(plugin, &manifest, root)?;
        let can = |capability: &str| initialized.can(capability);
        Ok(Self {
            name: plugin.name.clone(),
            reports: can(REPORT),
            hooks: can(HOOKS),
            connection,
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn before(&mut self, tasks: &[String]) -> Result<(), Error> {
        if self.hooks {
            self.connection.request::<Value>(
                "before",
                Before { tasks },
                "running its before hook",
            )?;
        }
        Ok(())
    }

    pub fn event(&mut self, event: &impl Serialize) {
        if self.reports {
            self.connection.notify("event", event);
        }
    }

    pub fn finish(&mut self) -> Result<Vec<String>, Error> {
        if !self.reports {
            return Ok(Vec::new());
        }
        let finished: Finished =
            self.connection
                .request("finish", json!({}), "writing its report")?;
        Ok(finished.files)
    }

    pub fn after(
        &mut self,
        tasks: &[String],
        status: &str,
        results: &[Outcome],
    ) -> Result<(), Error> {
        if self.hooks {
            self.connection.request::<Value>(
                "after",
                After {
                    tasks,
                    status,
                    results,
                },
                "running its after hook",
            )?;
        }
        Ok(())
    }

    pub fn end(self) {
        self.connection.shutdown();
    }
}
