use std::process::ExitCode;

use axle_engine::{Failed, add, edits};
use axle_ui::BOLD;

use crate::output;
use crate::repository;

pub(crate) fn run(plugin: &str, name: Option<&str>) -> ExitCode {
    output::finish(added(plugin, name), false)
}

fn added(plugin: &str, name: Option<&str>) -> Result<String, Failed> {
    let workspace = repository::discover()?;
    let added = add::plan(&workspace.root, plugin, name)?;
    edits::write(&workspace.root, std::slice::from_ref(&added.change))?;
    Ok(format!(
        "Added the plugin {BOLD}{}{BOLD:#} from {} to axle.toml.",
        added.name, added.source
    ))
}
