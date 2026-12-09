use std::process::{ExitCode, Stdio};

use axle_config::Config;
use axle_repository::Workspace;
use axle_ui::{BOLD, DIM};
use serde_json::{Value, json};

use crate::output;
use crate::repository::{self, Plugins};
use crate::settings;

struct Found {
    workspace: Workspace,
    config: Config,
}

pub(crate) fn run(json: bool) -> ExitCode {
    let found = repository::found().ok().map(|mut workspace| {
        let config = repository::settings(&mut workspace, Plugins::Optional);
        (workspace, config)
    });
    let found = match found {
        Some((workspace, Ok(config))) => Some(Found { workspace, config }),
        Some((_, Err(failed))) => return output::finish(Err(failed), json),
        None => None,
    };
    let report = report(found.as_ref());
    if json {
        axle_ui::line(
            &serde_json::to_string_pretty(&report).expect("a report always serializes to JSON"),
        );
        return ExitCode::SUCCESS;
    }
    output::finish(Ok(text(&report)), false)
}

fn report(found: Option<&Found>) -> Value {
    let manager = found.map(|found| found.workspace.package_manager.to_string());
    let repository = found.map(|Found { workspace, config }| {
        let plugins: Vec<Value> = config
            .plugins
            .iter()
            .map(|plugin| json!({ "name": plugin.name, "source": plugin.source }))
            .collect();
        json!({
            "root": workspace.root,
            "packageManager": {
                "name": manager,
                "version": manager.as_deref().and_then(|name| version(&name.to_lowercase())),
            },
            "packages": workspace.packages.len(),
            "plugins": plugins,
        })
    });
    let cache = found.map(|found| {
        let folder = settings::cache_folder(&found.config)
            .ok()
            .flatten()
            .map(|folder| folder.folder.value);
        let remote = settings::variable("AXLE_REMOTE_CACHE_URL").or_else(|| {
            found
                .config
                .cache
                .remote
                .url
                .as_ref()
                .map(|url| url.value.clone())
        });
        json!({ "folder": folder, "remote": remote.as_deref().map(without_credentials) })
    });
    json!({
        "formatVersion": crate::FORMAT_VERSION,
        "axle": {
            "version": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
        },
        "ci": settings::in_ci(),
        "repository": repository,
        "cache": cache,
        "tools": {
            "node": version("node"),
            "git": version("git"),
        },
    })
}

fn without_credentials(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let host = rest.split_once('/').map_or(rest, |(host, _)| host);
            match host.rsplit_once('@') {
                Some((_, bare)) => format!("{scheme}://{bare}{}", &rest[host.len()..]),
                None => url.to_owned(),
            }
        }
        None => url.to_owned(),
    }
}

fn version(tool: &str) -> Option<String> {
    let output = axle_run::shell(&format!("{tool} --version"), &[])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next()?.trim();
    let version = line.strip_prefix("git version ").unwrap_or(line);
    (!version.is_empty()).then(|| version.trim_start_matches('v').to_owned())
}

fn shown(value: &Value) -> String {
    match value {
        Value::Null => "none".to_owned(),
        Value::String(text) => text.clone(),
        Value::Bool(true) => "yes".to_owned(),
        Value::Bool(false) => "no".to_owned(),
        other => other.to_string(),
    }
}

fn text(report: &Value) -> String {
    let field = |name: &str, value: &Value| format!("  {DIM}{name:<17}{DIM:#}{}", shown(value));
    let mut lines = vec![
        format!("{BOLD}Axle{BOLD:#}"),
        field("Version:", &report["axle"]["version"]),
        field(
            "System:",
            &Value::from(format!(
                "{} {}",
                shown(&report["axle"]["os"]),
                shown(&report["axle"]["arch"])
            )),
        ),
        field("In CI:", &report["ci"]),
        String::new(),
        format!("{BOLD}Repository{BOLD:#}"),
    ];
    let repository = &report["repository"];
    if repository.is_null() {
        lines.push(format!(
            "  {DIM}none found in this folder or above it{DIM:#}"
        ));
    } else {
        let manager = &repository["packageManager"];
        let used = match manager["version"].as_str() {
            Some(version) => format!("{} {version}", shown(&manager["name"])),
            None => shown(&manager["name"]),
        };
        let plugins: Vec<String> = repository["plugins"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|plugin| format!("{} ({})", shown(&plugin["name"]), shown(&plugin["source"])))
            .collect();
        lines.extend([
            field("Root:", &repository["root"]),
            field("Package manager:", &Value::from(used)),
            field("Packages:", &repository["packages"]),
            field(
                "Plugins:",
                &Value::from(output::joined_or(&plugins, "none")),
            ),
            field("Cache folder:", &report["cache"]["folder"]),
            field("Remote cache:", &report["cache"]["remote"]),
        ]);
    }
    lines.extend([
        String::new(),
        format!("{BOLD}Tools{BOLD:#}"),
        field("Node.js:", &report["tools"]["node"]),
        field("Git:", &report["tools"]["git"]),
    ]);
    lines.join("\n")
}
