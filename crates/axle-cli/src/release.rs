use std::process::ExitCode;

use axle_engine::Failed;
use axle_engine::publish;
use axle_engine::release::{self, Choices, Plan, Planned, Prerelease};
use axle_ui::BOLD;

use crate::arguments::{ReleaseAction, ReleaseOptions};
use crate::output::{self, NOT_WRITTEN};
use crate::repository::{self, Plugins};

pub(crate) fn run(options: &ReleaseOptions) -> ExitCode {
    let done = match &options.action {
        None => released(options),
        Some(ReleaseAction::Add { packages, message }) => added(packages, message),
        Some(ReleaseAction::Publish { dry_run }) => published(*dry_run),
    };
    output::finish(done, false)
}

fn released(options: &ReleaseOptions) -> Result<String, Failed> {
    let (workspace, config) = repository::configured(Plugins::Required)?;
    let choices = Choices {
        pre: match &options.pre {
            Some(name) => Prerelease::Named(name.clone()),
            None if options.graduate => Prerelease::Graduate,
            None => Prerelease::Keep,
        },
        group: options.group.clone(),
    };
    let plan = release::plan(&workspace, &config, &release::today(), &choices)?;
    let dry_run = options.dry_run;
    if plan.releases.is_empty() {
        return Ok(
            "Nothing to release: no package has a commit or change file that calls for a new version since its last release."
                .to_owned(),
        );
    }
    let mut lines = versions(&plan);
    if dry_run {
        let files: Vec<&str> = plan
            .changes
            .iter()
            .map(|change| change.file.as_str())
            .chain(plan.removed.iter().map(String::as_str))
            .collect();
        lines.push(String::new());
        lines.push(format!("It would change {}.", files.join(", ")));
        for (file, section) in &plan.sections {
            lines.push(String::new());
            lines.push(format!("{BOLD}{file}{BOLD:#}"));
            lines.push(section.trim_end().to_owned());
        }
        lines.push(String::new());
        lines.push(NOT_WRITTEN.to_owned());
        return Ok(lines.join("\n"));
    }
    release::release(&workspace, &plan)?;
    lines.push(String::new());
    lines.push(format!(
        "Committed {BOLD}{}{BOLD:#} and tagged {}.",
        plan.message,
        plan.tags.join(", ")
    ));
    lines.push(format!(
        "Run {BOLD}git push --follow-tags{BOLD:#}, then {BOLD}axle release publish{BOLD:#}."
    ));
    Ok(lines.join("\n"))
}

fn versions(plan: &Plan) -> Vec<String> {
    if plan.groups.len() < 2 {
        return listed(&plan.releases.iter().collect::<Vec<_>>(), "");
    }
    let mut lines = Vec::new();
    for index in (1..plan.groups.len()).chain([0]) {
        let released: Vec<&Planned> = plan
            .releases
            .iter()
            .filter(|planned| planned.group == index)
            .collect();
        if released.is_empty() {
            continue;
        }
        if !lines.is_empty() {
            lines.push(String::new());
        }
        let heading = plan
            .groups
            .get(index)
            .filter(|name| !name.is_empty())
            .map_or("Outside any group", String::as_str);
        lines.push(format!("{BOLD}{heading}{BOLD:#}"));
        lines.extend(listed(&released, "  "));
    }
    lines
}

fn listed(released: &[&Planned], indent: &str) -> Vec<String> {
    let width = released
        .iter()
        .map(|planned| planned.name.chars().count())
        .max()
        .unwrap_or_default();
    released
        .iter()
        .map(|planned| {
            format!(
                "{indent}{:width$}  {} to {BOLD}{}{BOLD:#}",
                planned.name, planned.from, planned.to
            )
        })
        .collect()
}

fn added(packages: &[String], message: &str) -> Result<String, Failed> {
    let workspace = repository::discover()?;
    let mut pairs = Vec::new();
    for package in packages {
        let (name, bump) = package.rsplit_once('=').ok_or_else(|| {
            Failed::new(
                "change-file-has-a-mistake",
                &format!("{package} doesn't say how to bump it"),
                "Write each package as name=patch, name=minor or name=major.",
            )
        })?;
        pairs.push((name.to_owned(), bump.to_owned()));
    }
    let file = release::add(&workspace, &pairs, message)?;
    Ok(format!(
        "Created {BOLD}{file}{BOLD:#}. Commit it with the change it describes."
    ))
}

fn published(dry_run: bool) -> Result<String, Failed> {
    let (workspace, config) = repository::configured(Plugins::Required)?;
    let mut lines = publish::publish(&workspace, &config, dry_run)?;
    if dry_run {
        lines.push(String::new());
        lines.push("Nothing was published, because of --dry-run.".to_owned());
    }
    Ok(lines.join("\n"))
}
