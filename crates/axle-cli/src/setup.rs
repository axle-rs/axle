use std::process::ExitCode;

use axle_engine::Failed;
use axle_engine::agents::{self, Agent, Kept, Planned};
use axle_engine::edits;
use axle_ui::BOLD;

use crate::arguments;
use crate::output::{self, NOT_WRITTEN};
use crate::repository;

pub(crate) fn agents(agent: Option<arguments::Agent>, dry_run: bool) -> ExitCode {
    let chosen = agent.map_or_else(
        || Agent::ALL.to_vec(),
        |agent| {
            vec![match agent {
                arguments::Agent::Claude => Agent::Claude,
                arguments::Agent::Cursor => Agent::Cursor,
                arguments::Agent::Vscode => Agent::Vscode,
                arguments::Agent::Gemini => Agent::Gemini,
            }]
        },
    );
    output::finish(
        apply(&chosen, dry_run).map(|planned| report(&planned, dry_run)),
        false,
    )
}

fn apply(chosen: &[Agent], dry_run: bool) -> Result<Planned, Failed> {
    let workspace = repository::discover()?;
    let planned = agents::plan(&workspace, chosen)?;
    if !dry_run {
        edits::write(&workspace.root, &planned.changes)?;
    }
    Ok(planned)
}

fn report(planned: &Planned, dry_run: bool) -> String {
    let mut lines = if dry_run {
        output::diffs(&planned.changes)
    } else {
        output::edited(&planned.changes)
    };
    lines.extend(planned.kept.iter().map(|kept| match kept {
        Kept::Server(file) => format!("{BOLD}{file}{BOLD:#} already starts Axle's MCP server"),
        Kept::Guidance(file) => format!("{BOLD}{file}{BOLD:#} already has Axle's guidance"),
    }));
    lines.push(String::new());
    lines.push(if dry_run {
        NOT_WRITTEN.to_owned()
    } else if planned.changes.is_empty() {
        "Nothing to change.".to_owned()
    } else {
        "Commit these files, so every agent that opens the repository can use Axle's tools and guidance."
            .to_owned()
    });
    lines.join("\n")
}
