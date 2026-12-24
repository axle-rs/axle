use std::process::ExitCode;

use axle_engine::{Failed, edits, sync};

use crate::output::{self, NOT_WRITTEN};
use crate::repository::{self, Plugins};

pub(crate) fn run(check: bool, dry_run: bool) -> ExitCode {
    output::finish(synced(check, dry_run), false)
}

fn synced(check: bool, dry_run: bool) -> Result<String, Failed> {
    let (workspace, config) = repository::configured(Plugins::Required)?;
    if !sync::wanted(&config) {
        return Ok(
            "Nothing to sync: turn on typescriptReferences under [sync] in axle.toml to keep tsconfig.json references in step, or add a plugin that syncs files."
                .to_owned(),
        );
    }
    let changes = sync::plan(&workspace, &config)?;
    if check && !changes.is_empty() {
        let files: Vec<&str> = changes.iter().map(|change| change.file.as_str()).collect();
        return Err(Failed::new(
            "sync-out-of-date",
            &format!("these files are out of date: {}", files.join(", ")),
            "Run axle sync, then commit the files it changes.",
        ));
    }
    if changes.is_empty() {
        return Ok("Nothing to change.".to_owned());
    }
    if dry_run {
        let mut lines = output::diffs(&changes);
        lines.push(String::new());
        lines.push(NOT_WRITTEN.to_owned());
        return Ok(lines.join("\n"));
    }
    edits::write(&workspace.root, &changes)?;
    Ok(output::edited(&changes).join("\n"))
}
