use std::io;
use std::path::Path;
use std::process::Stdio;

use axle_run::Notice;

use crate::failed::Failed;

const FIX: &str =
    "Run the command by itself to see what went wrong, or fix it under [hooks] in axle.toml.";

#[derive(Debug)]
pub struct Failure {
    pub failed: Failed,
    pub code: u8,
}

fn run(
    root: &Path,
    line: &str,
    json: bool,
    environment: &[(&str, &str)],
) -> Result<i32, io::Error> {
    let mut command = axle_run::shell(line, &[]);
    command.current_dir(root).envs(environment.iter().copied());
    if json {
        command.stdout(Stdio::from(io::stderr()));
    }
    let status = command.status()?;
    Ok(status.code().unwrap_or(1))
}

pub fn before(root: &Path, commands: &[String], json: bool) -> Result<(), Failure> {
    for line in commands {
        let code = run(root, line, json, &[]).map_err(|error| Failure {
            failed: Failed::new(
                "before-hook-failed",
                &format!("the before hook \"{line}\" couldn't start: {error}"),
                "Check the command under [hooks] in axle.toml.",
            ),
            code: 1,
        })?;
        if code != 0 {
            return Err(Failure {
                failed: Failed::new(
                    "before-hook-failed",
                    &format!(
                        "the before hook \"{line}\" failed with exit code {code}, so no task ran"
                    ),
                    FIX,
                ),
                code: u8::try_from(code).unwrap_or(1),
            });
        }
    }
    Ok(())
}

#[must_use]
pub fn after(
    root: &Path,
    commands: &[String],
    json: bool,
    status: &str,
    report: Option<&str>,
) -> Vec<Notice> {
    let mut environment = vec![("AXLE_RUN_STATUS", status)];
    if let Some(report) = report {
        environment.push(("AXLE_RUN_REPORT", report));
    }
    commands
        .iter()
        .filter_map(|line| {
            let reason = match run(root, line, json, &environment) {
                Ok(0) => return None,
                Ok(code) => format!("failed with exit code {code}"),
                Err(error) => format!("couldn't start: {error}"),
            };
            Some(Notice::new(
                "after-hook-failed",
                &format!("the after hook \"{line}\" {reason}"),
                FIX,
            ))
        })
        .collect()
}
