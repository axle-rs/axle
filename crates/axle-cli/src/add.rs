use std::process::ExitCode;

use axle_engine::{Failed, add, edits};
use axle_ui::BOLD;

use crate::output;
use crate::repository;

pub(crate) fn run(plugins: &[String], name: Option<&str>) -> ExitCode {
    output::finish(added(plugins, name), false)
}

fn added(plugins: &[String], name: Option<&str>) -> Result<String, Failed> {
    if name.is_some() && plugins.len() > 1 {
        return Err(Failed::new(
            "invalid-value",
            &"--name renames one plugin, and you're adding several",
            "Add the plugin you want to rename by itself with axle add <plugin> --name <name>.",
        ));
    }
    let workspace = repository::discover()?;
    let mut lines = Vec::with_capacity(plugins.len());
    for plugin in plugins {
        let added = add::plan(&workspace.root, plugin, name)?;
        edits::write(&workspace.root, std::slice::from_ref(&added.change))?;
        lines.push(format!(
            "Added the plugin {BOLD}{}{BOLD:#} from {} to axle.toml.",
            added.name, added.source
        ));
    }
    Ok(lines.join("\n"))
}
