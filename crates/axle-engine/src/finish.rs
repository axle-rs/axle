use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use axle_repository::PackageManager;
use serde::Deserialize;
use serde_json::Value;

use crate::catalog;
use crate::edits;
use crate::failed::Failed;

const PNPM_WORKSPACE: &str = "pnpm-workspace.yaml";
const PNPM_STATE: &str = "node_modules/.modules.yaml";
const ALLOW_BUILDS: &str = "allowBuilds:";
const INDENT: &str = "    ";
const PACKAGE_JSON: &str = "package.json";
const FORMAT: &str = "format";
const NEEDS_BUILD: [&str; 2] = ["cypress", "detox"];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Installed {
    pub left_off: Vec<String>,
    pub built: Vec<String>,
}

pub fn install(
    target: &Path,
    manager: PackageManager,
    output_to_stderr: bool,
) -> Result<Installed, Failed> {
    let failed = |reason: String| {
        Failed::new(
            "install-failed",
            &format!("{} install didn't finish: {reason}", manager.program()),
            format!(
                "Fix what it printed, then run {} install in {}.",
                manager.program(),
                target.display()
            ),
        )
    };
    let program = which::which(manager.program()).map_err(|_| {
        Failed::new(
            "install-failed",
            &format!(
                "{} install didn't run: {} isn't installed",
                manager.program(),
                manager.program()
            ),
            format!(
                "Install {}, then run {} install in {}.",
                manager.program(),
                manager.program(),
                target.display()
            ),
        )
    })?;
    let mut command = Command::new(program);
    command.arg("install");
    if manager == PackageManager::Pnpm {
        command.arg("--config.strict-dep-builds=false");
    }
    if output_to_stderr {
        command.stdout(std::io::stderr());
    }
    let status = command
        .current_dir(target)
        .stdin(Stdio::null())
        .status()
        .map_err(|error| failed(error.to_string()))?;
    if !status.success() {
        return Err(failed(status.code().map_or_else(
            || "it was stopped".to_owned(),
            |code| format!("it stopped with exit code {code}"),
        )));
    }
    if manager != PackageManager::Pnpm {
        return Ok(Installed::default());
    }
    let (needed, others): (Vec<String>, Vec<String>) = ignored_builds(target)
        .into_iter()
        .partition(|name| NEEDS_BUILD.contains(&name.as_str()));
    let left_off = list_builds(target, &others, false)?;
    let built = list_builds(target, &needed, true)?;
    if !built.is_empty() {
        let status = Command::new(
            which::which(manager.program()).map_err(|error| failed(error.to_string()))?,
        )
        .arg("rebuild")
        .args(&built)
        .current_dir(target)
        .stdin(Stdio::null())
        .stdout(if output_to_stderr {
            Stdio::from(std::io::stderr())
        } else {
            Stdio::inherit()
        })
        .status()
        .map_err(|error| failed(error.to_string()))?;
        if !status.success() {
            return Err(failed(format!(
                "its rebuild of {} didn't finish",
                built.join(", ")
            )));
        }
    }
    Ok(Installed { left_off, built })
}

impl Installed {
    #[must_use]
    pub fn note(&self) -> Option<String> {
        let mut notes = Vec::new();
        if !self.built.is_empty() {
            notes.push(format!(
                "Ran the build scripts of {}, which it needs to work, and allowed them in pnpm-workspace.yaml",
                self.built.join(", ")
            ));
        }
        if !self.left_off.is_empty() {
            notes.push(format!(
                "Left the build scripts of {} off in pnpm-workspace.yaml; set one to true under allowBuilds if it needs to run",
                self.left_off.join(", ")
            ));
        }
        (!notes.is_empty()).then(|| notes.join(". "))
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PnpmState {
    #[serde(default)]
    ignored_builds: Vec<String>,
}

fn ignored_builds(target: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(target.join(PNPM_STATE)) else {
        return Vec::new();
    };
    let state: PnpmState = serde_saphyr::from_str(&text).unwrap_or_default();
    let names: BTreeSet<String> = state
        .ignored_builds
        .iter()
        .map(|found| match found.rfind('@') {
            Some(at) if at > 0 => found[..at].to_owned(),
            _ => found.clone(),
        })
        .collect();
    names.into_iter().collect()
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PnpmWorkspace {
    #[serde(default)]
    allow_builds: BTreeMap<String, Value>,
}

fn quoted(name: &str) -> String {
    if name.starts_with('@') {
        format!("'{name}'")
    } else {
        name.to_owned()
    }
}

fn list_builds(target: &Path, names: &[String], allowed: bool) -> Result<Vec<String>, Failed> {
    let file = target.join(PNPM_WORKSPACE);
    let before = fs::read_to_string(&file).unwrap_or_default();
    let listed: PnpmWorkspace = serde_saphyr::from_str(&before).unwrap_or_default();
    let missing: Vec<String> = names
        .iter()
        .filter(|name| !listed.allow_builds.contains_key(*name))
        .cloned()
        .collect();
    if missing.is_empty() {
        return Ok(missing);
    }
    let mut lines: Vec<String> = before.lines().map(str::to_owned).collect();
    if let Some(header) = lines
        .iter()
        .position(|line| line.trim_end() == ALLOW_BUILDS)
    {
        let indent = lines
            .get(header + 1)
            .map(|line| &line[..line.len() - line.trim_start().len()])
            .filter(|indent| !indent.is_empty())
            .unwrap_or(INDENT)
            .to_owned();
        for (offset, name) in missing.iter().enumerate() {
            lines.insert(
                header + 1 + offset,
                format!("{indent}{}: {allowed}", quoted(name)),
            );
        }
    } else {
        if lines.last().is_some_and(|line| !line.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push(ALLOW_BUILDS.to_owned());
        lines.extend(
            missing
                .iter()
                .map(|name| format!("{INDENT}{}: {allowed}", quoted(name))),
        );
    }
    let mut after = lines.join("\n");
    after.push('\n');
    fs::write(&file, after).map_err(|error| edits::not_written(PNPM_WORKSPACE, &error))?;
    Ok(missing)
}

fn manifest(target: &Path, folder: &str) -> Option<Value> {
    let text = fs::read_to_string(target.join(folder).join(PACKAGE_JSON)).ok()?;
    serde_json::from_str(&text).ok()
}

fn dependencies(manifest: &Value) -> BTreeSet<String> {
    ["dependencies", "devDependencies"]
        .iter()
        .filter_map(|field| manifest[*field].as_object())
        .flat_map(|listed| listed.keys().cloned())
        .collect()
}

#[must_use]
pub fn detected(target: &Path, folders: &[String], added: &[String]) -> Vec<String> {
    let listed: BTreeSet<String> = folders
        .iter()
        .filter_map(|folder| manifest(target, folder))
        .flat_map(|manifest| dependencies(&manifest))
        .collect();
    let used: BTreeSet<&String> = listed
        .iter()
        .filter(|name| {
            !listed.contains(&format!("rollup-plugin-{name}"))
                && !listed.contains(&format!("{name}-loader"))
        })
        .collect();
    catalog::plugins()
        .into_iter()
        .filter(|listed| listed.official && !added.contains(&listed.name))
        .filter(|listed| {
            listed
                .detects
                .iter()
                .any(|dependency| used.contains(dependency))
        })
        .map(|listed| listed.name)
        .collect()
}

#[must_use]
pub fn formatted(target: &Path, folders: &[String]) -> Vec<String> {
    folders
        .iter()
        .filter_map(|folder| manifest(target, folder))
        .filter(|manifest| manifest["scripts"][FORMAT].is_string())
        .filter_map(|manifest| manifest["name"].as_str().map(str::to_owned))
        .collect()
}

pub fn format(target: &Path, packages: &[String]) -> Result<(), Failed> {
    let failed = |reason: String| {
        Failed::new(
            "format-failed",
            &format!("the format task didn't finish: {reason}"),
            format!(
                "Fix what it printed, then run axle run format in {}.",
                target.display()
            ),
        )
    };
    let program = std::env::current_exe().map_err(|error| failed(error.to_string()))?;
    let mut command = Command::new(program);
    command.args([
        "run",
        FORMAT,
        "--ui",
        "stream",
        "--output-logs",
        "errors-only",
        "--cache",
        "none",
    ]);
    for package in packages {
        command.args(["--filter", package]);
    }
    let status = command
        .current_dir(target)
        .stdin(Stdio::null())
        .stdout(std::io::stderr())
        .status()
        .map_err(|error| failed(error.to_string()))?;
    if status.success() {
        return Ok(());
    }
    Err(failed(status.code().map_or_else(
        || "it was stopped".to_owned(),
        |code| format!("it stopped with exit code {code}"),
    )))
}

pub fn add_plugin(target: &Path, plugin: &str) -> Result<(), Failed> {
    let added = crate::add::plan(target, plugin, None)?;
    edits::write(target, &[added.change])
}
