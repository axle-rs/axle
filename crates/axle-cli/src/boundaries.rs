use std::process::ExitCode;

use axle_boundaries::Severity;
use axle_engine::Failed;
use axle_engine::boundaries::{self, Checked};
use serde_json::json;

use crate::arguments::BoundariesOptions;
use crate::output::{self, counted};
use crate::repository::Plugins;
use crate::{list, repository};

pub(crate) fn run(options: &BoundariesOptions) -> ExitCode {
    match checked(options) {
        Ok(checked) if options.json => {
            axle_ui::line(&format!(
                "{:#}",
                json!({
                    "formatVersion": crate::FORMAT_VERSION,
                    "projects": checked.projects,
                    "dependencies": checked.dependencies,
                    "imports": checked.imports,
                    "problems": checked.problems,
                })
            ));
            exit(&checked)
        }
        Ok(checked) => {
            for problem in &checked.problems {
                match problem.severity {
                    Severity::Error => axle_ui::error(&problem.message, &problem.hint),
                    Severity::Warning => axle_ui::warning(&problem.message, &problem.hint),
                }
            }
            let scope = format!(
                "{}, {} and {}",
                counted(checked.projects, "project"),
                if checked.dependencies == 1 {
                    "1 dependency".to_owned()
                } else {
                    format!("{} dependencies", checked.dependencies)
                },
                counted(checked.imports, "import"),
            );
            let errors = errors(&checked);
            let warnings = checked.problems.len() - errors;
            let line = match (errors, warnings) {
                (0, 0) => format!("No problems in {scope}."),
                (0, _) => format!(
                    "\nNo problems and {} in {scope}.",
                    counted(warnings, "warning")
                ),
                (_, 0) => format!("\n{} in {scope}.", counted(errors, "problem")),
                _ => format!(
                    "\n{} and {} in {scope}.",
                    counted(errors, "problem"),
                    counted(warnings, "warning")
                ),
            };
            axle_ui::line(&line);
            exit(&checked)
        }
        Err(failed) => output::finish(Err(failed), options.json),
    }
}

fn errors(checked: &Checked) -> usize {
    checked
        .problems
        .iter()
        .filter(|problem| problem.severity == Severity::Error)
        .count()
}

fn exit(checked: &Checked) -> ExitCode {
    if errors(checked) == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn checked(options: &BoundariesOptions) -> Result<Checked, Failed> {
    let mut workspace = repository::discover()?;
    let config = repository::settings(&mut workspace, Plugins::Required)?;
    let chosen = list::chosen(
        &workspace,
        &config,
        &options.filter,
        options.affected,
        &options.compare,
    )?;
    boundaries::check(&workspace, &config, &chosen)
}
