use std::fs;
use std::io;
use std::path::Path;

use axle_repository::json;
use axle_repository::{Error, Workspace};

use crate::PACKAGE;
use crate::edits::{CONFIG, Change, GITIGNORE, MANIFEST};
use crate::failed::Failed;

pub(crate) const SCHEMA: &str = "#:schema ./node_modules/@axle-rs/axle/axle.schema.json\n";

#[derive(Debug)]
pub struct Planned {
    pub changes: Vec<Change>,
    pub install: Option<String>,
}

pub fn plan(workspace: &Workspace, force: bool) -> Result<Planned, Failed> {
    let root = &workspace.root;
    let before = existing(root, CONFIG)?;
    if before.is_some() && !force {
        return Err(Failed::new(
            "config-already-exists",
            &format!("{CONFIG} already exists"),
            "Run axle init --force to replace it, or edit it by hand.",
        ));
    }
    let mut changes = vec![Change {
        file: CONFIG.to_owned(),
        before,
        after: SCHEMA.to_owned(),
    }];
    let dependency = dependency(root)?;
    let install = dependency
        .is_some()
        .then(|| format!("{} install", workspace.package_manager.program()));
    changes.extend(dependency);
    changes.extend(ignored(root)?);
    Ok(Planned { changes, install })
}

fn dependency(root: &Path) -> Result<Option<Change>, Failed> {
    let file = MANIFEST;
    let Some(text) = existing(root, file)? else {
        return Ok(None);
    };
    let parsed = json::parse(&text, file)?;
    let listed = ["dependencies", "devDependencies"].iter().any(|field| {
        parsed
            .get(field)
            .and_then(|found| found.get(PACKAGE))
            .is_some()
    });
    if listed {
        return Ok(None);
    }
    let after = json::with_entry(
        &text,
        file,
        "devDependencies",
        PACKAGE,
        &format!("^{}", env!("CARGO_PKG_VERSION")),
    )?;
    Ok(Some(Change {
        file: file.to_owned(),
        before: Some(text),
        after,
    }))
}

fn ignored(root: &Path) -> Result<Option<Change>, Failed> {
    let file = GITIGNORE;
    let before = existing(root, file)?;
    let text = before.as_deref().unwrap_or_default();
    let listed = text.lines().any(|line| {
        matches!(
            line.trim().trim_start_matches('/').trim_end_matches('/'),
            ".axle"
        )
    });
    if listed {
        return Ok(None);
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let separator = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        newline
    };
    Ok(Some(Change {
        file: file.to_owned(),
        after: format!("{text}{separator}.axle/{newline}"),
        before,
    }))
}

fn existing(root: &Path, file: &str) -> Result<Option<String>, Failed> {
    match fs::read_to_string(root.join(file)) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::Read {
            file: Some(file.to_owned()),
            reason: error.to_string(),
        }
        .into()),
    }
}
