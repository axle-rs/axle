use std::path::Path;

use axle_globwalk::{Search, Unreadable};

use crate::file::RootFile;
use crate::merge::Layer;
use crate::{Error, FILE, Warning};

pub(crate) struct Found {
    pub(crate) folders: Vec<String>,
    pub(crate) warnings: Vec<Warning>,
}

pub(crate) fn find(
    root: &Path,
    layer: Option<&Layer<RootFile>>,
    packages: &[&str],
) -> Result<Found, Error> {
    let Some((layer, patterns)) = layer.and_then(|layer| {
        layer
            .file
            .projects
            .as_ref()
            .map(|patterns| (layer, patterns))
    }) else {
        return Ok(Found {
            folders: Vec::new(),
            warnings: Vec::new(),
        });
    };
    let search = Search {
        patterns: patterns.value(),
        marker: FILE,
    };
    let found = axle_globwalk::walk(root, &search, |_, _| ())
        .map_err(|error| layer.mistake(patterns, &error.to_string()))?;
    let mut warnings: Vec<Warning> = found
        .unmatched
        .into_iter()
        .map(|pattern| Warning::UnmatchedProjects { pattern })
        .collect();
    warnings.extend(
        found
            .unreadable
            .into_iter()
            .map(|Unreadable { folder, reason }| Warning::UnreadableFolder { folder, reason }),
    );
    let folders = found
        .folders
        .into_iter()
        .map(|(folder, ())| folder.as_str().to_owned())
        .filter(|folder| !packages.contains(&folder.as_str()))
        .collect();
    Ok(Found { folders, warnings })
}
