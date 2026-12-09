use std::process::ExitCode;

use axle_engine::Failed;
use axle_engine::edits;
use axle_engine::init::{self, Planned};
use axle_ui::BOLD;

use crate::output::{self, NOT_WRITTEN};
use crate::repository;

pub(crate) fn run(force: bool, dry_run: bool) -> ExitCode {
    output::finish(
        apply(force, dry_run).map(|planned| report(&planned, dry_run)),
        false,
    )
}

fn apply(force: bool, dry_run: bool) -> Result<Planned, Failed> {
    let workspace = repository::discover()?;
    let planned = init::plan(&workspace, force)?;
    if !dry_run {
        edits::write(&workspace.root, &planned.changes)?;
    }
    Ok(planned)
}

fn report(planned: &Planned, dry_run: bool) -> String {
    let mut lines: Vec<String> = if dry_run {
        vec![output::diffs(&planned.changes).join("\n\n")]
    } else {
        output::edited(&planned.changes)
    };
    let next = if dry_run {
        Some(NOT_WRITTEN.to_owned())
    } else {
        planned
            .install
            .as_ref()
            .map(|install| format!("Next, run {BOLD}{install}{BOLD:#} to install Axle."))
    };
    if let Some(next) = next {
        lines.push(String::new());
        lines.push(next);
    }
    lines.join("\n")
}
