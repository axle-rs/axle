use std::fmt::Write;
use std::process::ExitCode;

use axle_config::Config;
use axle_engine::{Failed, compare};
use axle_query::{Project, Repository, Task};
use axle_repository::{Kind, Package, PackageKind, Workspace};
use axle_task_graph::Request;
use axle_ui::{BOLD, DIM};
use serde_json::{Map, Value, json};

use crate::arguments::{Compare, ListOptions};
use crate::output::{self, counted, joined_or};
use crate::repository;

const LEGEND: &str = "\nScripts are the commands in a package's package.json that you can run, like build or test.\nDepends on lists the packages in this repository that a package uses, so they have to be built before it.";
const PROJECTS: &str = "Projects are folders listed under projects in axle.toml, in any language. Their tasks are the commands in their own axle.toml.";

pub(crate) fn run(options: &ListOptions) -> ExitCode {
    let mut workspace = match repository::discover() {
        Ok(workspace) => workspace,
        Err(error) => {
            if options.json {
                output::json_error(
                    error.file().as_deref(),
                    error.location(),
                    error.code(),
                    &error.to_string(),
                    &error.hint(),
                );
            } else {
                axle_ui::error(&error.to_string(), &error.hint());
            }
            return ExitCode::FAILURE;
        }
    };
    let shown = repository::settings(&mut workspace, repository::plugins(options.affected))
        .and_then(|config| {
            let chosen = chosen(
                &workspace,
                &config,
                &options.filter,
                options.affected,
                &options.compare,
            )?;
            Ok(match (&options.tasks, options.json) {
                (Some(names), true) => {
                    format!("{:#}", task_listing(&workspace, &config, &chosen, names))
                }
                (Some(names), false) => tasks(&workspace, &config, &chosen, names),
                (None, true) => {
                    serde_json::to_string_pretty(&listing(&workspace, &config, &chosen))
                        .unwrap_or_default()
                }
                (None, false) => summary(&workspace, &chosen),
            })
        });
    output::finish(shown, options.json)
}

pub(crate) fn chosen(
    workspace: &Workspace,
    config: &Config,
    filter: &[String],
    affected: bool,
    compare: &Compare,
) -> Result<Vec<bool>, Failed> {
    if filter.is_empty() && !affected {
        return Ok(vec![true; workspace.packages.len()]);
    }
    let request = Request {
        filters: filter.to_vec(),
        ..Request::default()
    };
    let (request, _) = compare::request(
        workspace,
        config,
        request,
        affected,
        &compare.into(),
        &mut |warning| axle_ui::warning(&warning.to_string(), warning.hint()),
    )?;
    let selected = axle_task_graph::select(workspace, &request).map_err(Failed::from)?;
    for warning in &selected.warnings {
        axle_ui::warning(&warning.to_string(), warning.hint());
    }
    Ok(selected.packages)
}

pub(crate) fn listing(workspace: &Workspace, config: &Config, chosen: &[bool]) -> Value {
    let mut listed = Map::from_iter([("formatVersion".to_owned(), json!(crate::FORMAT_VERSION))]);
    let mut repository = axle_query::repository(workspace, config);
    let mut keep = chosen.iter();
    repository
        .packages
        .retain(|_| keep.next().copied().unwrap_or(true));
    if let Ok(Value::Object(fields)) = serde_json::to_value(repository) {
        listed.extend(fields);
    }
    Value::Object(listed)
}

fn wanted(names: &[String], task: &str) -> bool {
    names.is_empty() || names.iter().any(|name| name == task)
}

fn task_listing(
    workspace: &Workspace,
    config: &Config,
    chosen: &[bool],
    names: &[String],
) -> Value {
    let repository = axle_query::repository(workspace, config);
    let tasks: Vec<Value> = chosen_tasks(&repository, chosen, names)
        .map(|(project, task)| {
            let mut fields = json!({
                "task": format!("{}#{}", project.name, task.name),
                "package": project.name,
            });
            if let (Value::Object(fields), Ok(Value::Object(more))) =
                (&mut fields, serde_json::to_value(task))
            {
                fields.extend(more);
            }
            fields
        })
        .collect();
    json!({ "formatVersion": crate::FORMAT_VERSION, "tasks": tasks })
}

fn chosen_tasks<'a>(
    repository: &'a Repository<'_>,
    chosen: &'a [bool],
    names: &'a [String],
) -> impl Iterator<Item = (&'a Project<'a>, &'a Task)> {
    repository
        .packages
        .iter()
        .zip(chosen)
        .filter(|(_, chosen)| **chosen)
        .flat_map(move |(project, _)| {
            project
                .tasks
                .iter()
                .filter(move |task| wanted(names, &task.name))
                .map(move |task| (project, task))
        })
}

fn tasks(workspace: &Workspace, config: &Config, chosen: &[bool], names: &[String]) -> String {
    let repository = axle_query::repository(workspace, config);
    let lines: Vec<(String, String, Option<String>)> = chosen_tasks(&repository, chosen, names)
        .map(|(project, task)| {
            (
                format!("{}#{}", project.name, task.name),
                task.command.clone().unwrap_or_default(),
                task.description.clone(),
            )
        })
        .collect();
    if lines.is_empty() {
        return "No tasks match.".to_owned();
    }
    let width = lines
        .iter()
        .map(|(name, _, _)| name.chars().count())
        .max()
        .unwrap_or(0);
    lines
        .iter()
        .map(|(name, command, description)| {
            let mut line = format!("{BOLD}{name:width$}{BOLD:#}  {DIM}{command}{DIM:#}");
            if let Some(description) = description {
                let _ = write!(line, "\n{:width$}  {DIM}{description}{DIM:#}", "");
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn summary(workspace: &Workspace, chosen: &[bool]) -> String {
    let shown: Vec<&Package> = workspace
        .packages
        .iter()
        .zip(chosen)
        .filter_map(|(package, chosen)| chosen.then_some(package))
        .collect();
    let count = shown.len();
    let projects = shown
        .iter()
        .filter(|package| package.kind != PackageKind::Package)
        .count();
    let found = match (count - projects, projects) {
        (0, 0) => "no packages".to_owned(),
        (packages, 0) => counted(packages, "package"),
        (0, projects) => counted(projects, "project"),
        (packages, projects) => format!(
            "{} and {}",
            counted(packages, "package"),
            counted(projects, "project")
        ),
    };
    let matching = if count == workspace.packages.len() {
        ""
    } else {
        " matching the filter"
    };
    let mut lines = vec![
        format!(
            "Axle found {BOLD}{found}{BOLD:#}{matching} in {}.",
            workspace.root.display()
        ),
        format!(
            "The {} is managed with {}.",
            match workspace.kind {
                Kind::Monorepo => "monorepo",
                Kind::SinglePackage => "repository",
            },
            workspace.package_manager
        ),
    ];
    for package in shown {
        let kind = match (package.kind, &package.plugin) {
            (PackageKind::Package, _) => String::new(),
            (PackageKind::Plugin, Some(plugin)) => format!(" (project from the plugin {plugin})"),
            (PackageKind::Project | PackageKind::Plugin, _) => " (project)".to_owned(),
        };
        lines.extend([
            String::new(),
            format!("{BOLD}{}{BOLD:#}{DIM}{kind}{DIM:#}", package.name),
            format!("  {DIM}Folder:{DIM:#}      {}", package.path),
            format!(
                "  {DIM}Scripts:{DIM:#}     {}",
                joined_or(&package.scripts, "none")
            ),
            format!(
                "  {DIM}Depends on:{DIM:#}  {}",
                joined_or(&package.dependencies, "no other package here")
            ),
        ]);
        if !package.tags.is_empty() {
            lines.push(format!(
                "  {DIM}Tags:{DIM:#}        {}",
                package.tags.join(", ")
            ));
        }
    }
    if count > 0 {
        lines.push(format!("{DIM}{LEGEND}{DIM:#}"));
        if projects > 0 {
            lines.push(format!("{DIM}{PROJECTS}{DIM:#}"));
        }
    }
    lines.join("\n")
}
