use std::process::ExitCode;

use axle_config::PluginEntry;
use axle_engine::Failed;
use axle_engine::catalog::{self, Listed};
use axle_ui::{BOLD, DIM};
use serde_json::json;

use crate::output;
use crate::repository;

fn used() -> Result<Vec<PluginEntry>, Failed> {
    let workspace = repository::discover()?;
    Ok(axle_config::read_root(&workspace.root)?.plugins())
}

fn section(title: &str, listed: &[&Listed], used: &[PluginEntry]) -> Vec<String> {
    let mut lines = vec![String::new(), format!("{BOLD}{title}{BOLD:#}")];
    if listed.is_empty() {
        lines.push(format!("  {DIM}none yet{DIM:#}"));
    }
    let width = listed
        .iter()
        .map(|plugin| plugin.name.chars().count())
        .max()
        .unwrap_or(0);
    for plugin in listed {
        let marker = if used.iter().any(|entry| entry.name == plugin.name) {
            format!("  {DIM}(used){DIM:#}")
        } else {
            String::new()
        };
        lines.push(format!(
            "  {:width$}  {}{marker}",
            plugin.name, plugin.description
        ));
        if !plugin.generators.is_empty() {
            let generators: Vec<String> = plugin
                .generators
                .iter()
                .map(|generator| format!("{}:{generator}", plugin.name))
                .collect();
            lines.push(format!(
                "  {:width$}  {DIM}generators: {}{DIM:#}",
                "",
                generators.join(", ")
            ));
        }
    }
    lines
}

pub(crate) fn run(json: bool) -> ExitCode {
    let used = match used() {
        Ok(used) => used,
        Err(Failed {
            code,
            message,
            hint,
        }) => {
            if json {
                output::json_error(None, None, code, &message, &hint);
            } else {
                axle_ui::error(&message, &hint);
            }
            return ExitCode::FAILURE;
        }
    };
    let all = catalog::plugins();
    if json {
        let listed: Vec<serde_json::Value> = all
            .iter()
            .map(|plugin| {
                let mut value = json!(plugin);
                value["used"] = json!(used.iter().any(|entry| entry.name == plugin.name));
                value
            })
            .collect();
        let used: Vec<serde_json::Value> = used
            .iter()
            .map(|entry| json!({ "name": entry.name, "source": entry.source }))
            .collect();
        axle_ui::line(
            &serde_json::to_string_pretty(&json!({
                "formatVersion": crate::FORMAT_VERSION,
                "plugins": listed,
                "used": used,
            }))
            .unwrap_or_default(),
        );
        return ExitCode::SUCCESS;
    }
    let (official, community): (Vec<&Listed>, Vec<&Listed>) =
        all.iter().partition(|plugin| plugin.official);
    let mut lines = vec![
        "Plugins teach Axle other languages and tools. Add one with axle add <name>.".to_owned(),
    ];
    lines.extend(section("Official", &official, &used));
    lines.extend(section("Community", &community, &used));
    lines.push(String::new());
    if used.is_empty() {
        lines.push("This repository uses no plugins.".to_owned());
    } else {
        lines.push(format!("{BOLD}This repository uses{BOLD:#}"));
        for entry in &used {
            lines.push(format!("  {}  {DIM}{}{DIM:#}", entry.name, entry.source));
        }
    }
    axle_ui::line(&lines.join(
        "
",
    ));
    ExitCode::SUCCESS
}
