use std::process::ExitCode;

use axle_engine::migrate::Planned;
use axle_engine::{Failed, edits, migrate, plugins};

use crate::output::{self, NOT_WRITTEN};
use crate::repository::{self, Plugins};

const PACKAGE_JSON: &str = "package.json";

pub(crate) fn run(check: bool, dry_run: bool, upgrade: bool) -> ExitCode {
    output::finish(migrated(check, dry_run, upgrade), false)
}

fn migrated(check: bool, dry_run: bool, upgrade: bool) -> Result<String, Failed> {
    let workspace = repository::discover()?;
    let settings = migrate::plan(&workspace.root)?;
    let pending = !settings.changes.is_empty();
    if pending && !check && !dry_run {
        edits::write(&workspace.root, &settings.changes)?;
    }
    let later = upgrade && pending && (check || dry_run);
    let (upgrades, upgrading) = if upgrade && !later {
        upgraded()?
    } else {
        (Planned::default(), true)
    };
    let mut changes = settings.changes;
    changes.extend(upgrades.changes.iter().cloned());
    if changes.is_empty() {
        return Ok(if !upgrade {
            "Nothing to migrate: the settings are up to date."
        } else if upgrading {
            "Nothing to migrate: the settings and the tools the plugins upgrade are up to date."
        } else {
            "Nothing to migrate: the settings are up to date, and no plugin in axle.toml upgrades anything."
        }
        .to_owned());
    }
    if check {
        let files: Vec<&str> = changes.iter().map(|change| change.file.as_str()).collect();
        return Err(Failed::new(
            "migration-needed",
            &format!("these files need migrating: {}", files.join(", ")),
            if upgrade {
                "Run axle migrate --upgrade, then commit the files it changes."
            } else {
                "Run axle migrate, then commit the files it changes."
            },
        ));
    }
    let mut lines = if dry_run {
        output::diffs(&changes)
    } else {
        edits::write(&workspace.root, &upgrades.changes)?;
        output::edited(&changes)
    };
    lines.push(String::new());
    lines.extend(settings.lines);
    lines.extend(upgrades.lines);
    if later {
        lines.push(String::new());
        lines.push(
            "The plugins' upgrades show once the settings are migrated: run axle migrate, then axle migrate --upgrade --dry-run."
                .to_owned(),
        );
    }
    if !dry_run
        && upgrades
            .changes
            .iter()
            .any(|change| change.file.rsplit('/').next() == Some(PACKAGE_JSON))
    {
        lines.push(String::new());
        lines.push(
            "Install the dependencies again, so the lockfile has the new versions.".to_owned(),
        );
    }
    if dry_run {
        lines.push(String::new());
        lines.push(NOT_WRITTEN.to_owned());
    }
    Ok(lines.join("\n"))
}

fn upgraded() -> Result<(Planned, bool), Failed> {
    let (workspace, config) = repository::configured(Plugins::Required)?;
    if !plugins::upgrades_anything(&config) {
        return Ok((Planned::default(), false));
    }
    Ok((migrate::upgrade(&workspace, &config)?, true))
}
