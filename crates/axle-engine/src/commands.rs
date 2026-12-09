use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::thread;

use crate::failed::Failed;

const FIX: &str = "Run the command by itself at the repository root to see what went wrong, or fix it in inputs in axle.toml.";

pub(crate) fn outputs(
    root: &Path,
    commands: &[&str],
    environment: Option<&[(String, String)]>,
) -> Result<HashMap<String, String>, Failed> {
    thread::scope(|scope| {
        let running: Vec<_> = commands
            .iter()
            .map(|line| scope.spawn(move || output(root, line, environment)))
            .collect();
        commands
            .iter()
            .zip(running)
            .map(|(line, running)| {
                let output = running
                    .join()
                    .unwrap_or_else(|_| Err(failed(line, "stopped unexpectedly", "")))?;
                Ok(((*line).to_owned(), output))
            })
            .collect()
    })
}

fn output(
    root: &Path,
    line: &str,
    environment: Option<&[(String, String)]>,
) -> Result<String, Failed> {
    let mut command = axle_run::shell(line, &[]);
    command.current_dir(root).stdin(Stdio::null());
    if let Some(environment) = environment {
        command.env_clear().envs(environment.iter().cloned());
    }
    let output = command
        .output()
        .map_err(|error| failed(line, "couldn't start", &error.to_string()))?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        let how = output.status.code().map_or_else(
            || "was stopped".to_owned(),
            |code| format!("failed with exit code {code}"),
        );
        let reason = stderr
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or_default();
        return Err(failed(line, &how, reason));
    }
    Ok(format!(
        "{}\0{stderr}",
        String::from_utf8_lossy(&output.stdout)
    ))
}

fn failed(line: &str, how: &str, reason: &str) -> Failed {
    let mut message =
        format!("the input command `{line}` {how}, so Axle can't hash the tasks that use it");
    if !reason.is_empty() {
        message = format!("{message}: {reason}");
    }
    Failed::new("input-command-failed", &message, FIX)
}
