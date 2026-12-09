use std::process::ExitCode;

use axle_engine::Failed;
use axle_engine::import::{self, Imported};
use axle_ui::BOLD;

use crate::output;
use crate::repository;

pub(crate) fn run(source: &str, folder: &str, branch: Option<&str>) -> ExitCode {
    output::finish(imported(source, folder, branch), false)
}

fn imported(source: &str, folder: &str, branch: Option<&str>) -> Result<String, Failed> {
    let workspace = repository::discover()?;
    let Imported {
        folder,
        in_workspace,
        install,
    } = import::import(&workspace, source, folder, branch)?;
    let next = if in_workspace {
        format!("Run {BOLD}{install}{BOLD:#} to link its packages into the workspace.")
    } else {
        format!(
            "{folder} isn't in the workspace yet: add it to the workspace's folders, then run {BOLD}{install}{BOLD:#}."
        )
    };
    Ok(format!(
        "Imported {} into {BOLD}{folder}{BOLD:#}, with its history.\n\n{next}",
        import::shown(source)
    ))
}
