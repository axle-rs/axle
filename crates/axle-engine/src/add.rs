use std::path::Path;

use axle_paths::RelativePath;
use axle_plugin::{Manifest, Remote, Source};
use toml_edit::{Item, Table, value};

use crate::catalog;
use crate::edits::{self, CONFIG, Change};
use crate::failed::Failed;
use crate::plugins;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug)]
pub struct Added {
    pub name: String,
    pub source: String,
    pub change: Change,
}

fn unknown(what: &str) -> Failed {
    Failed::new(
        "unknown-plugin",
        &format!("there's no plugin named {what} among the official and community plugins"),
        "Run axle plugins to see them, or give a folder, npm:<package> or an https:// address of a .tar.gz.",
    )
}

fn folder(root: &Path, given: &str) -> String {
    let path = Path::new(given);
    let inside = if path.is_absolute() {
        match path.strip_prefix(root) {
            Ok(inside) => inside,
            Err(_) => return given.replace('\\', "/"),
        }
    } else {
        path
    };
    let relative = RelativePath::new(inside).to_string();
    if relative.starts_with('.') {
        relative
    } else {
        format!("./{relative}")
    }
}

fn matching(listed: bool, remote: &Remote) -> Option<Remote> {
    match remote {
        Remote::Npm { name, version } if listed && version.is_empty() => Some(Remote::Npm {
            name: name.clone(),
            version: VERSION.to_owned(),
        }),
        _ => None,
    }
}

fn found(root: &Path, what: &str) -> Result<(Manifest, String, Option<String>), Failed> {
    let listed = catalog::plugins()
        .into_iter()
        .find(|listed| listed.name == what);
    let given = listed
        .as_ref()
        .map_or(what, |listed| listed.source.as_str());
    match Source::parse(given) {
        Source::Folder(given) => {
            let at = root.join(&given);
            if !at.is_dir() {
                return Err(if listed.is_none() && !given.contains(['/', '\\', '.']) {
                    unknown(what)
                } else {
                    Failed::from(axle_plugin::Error::NotFound {
                        plugin: what.to_owned(),
                        folder: at.display().to_string(),
                    })
                });
            }
            let (manifest, _) = Manifest::read(what, &at)?;
            Ok((manifest, folder(root, &given), None))
        }
        Source::Remote(remote) => {
            let store = plugins::store().ok_or_else(crate::caching::no_folder)?;
            let downloaded = match matching(listed.is_some(), &remote) {
                Some(pinned) => axle_plugin::download(what, &pinned, &store).or_else(|error| {
                    if matches!(error, axle_plugin::Error::Download { .. }) {
                        axle_plugin::download(what, &remote, &store)
                    } else {
                        Err(error)
                    }
                })?,
                None => axle_plugin::download(what, &remote, &store)?,
            };
            let (manifest, _) = Manifest::read(what, &downloaded.folder)?;
            Ok((
                manifest,
                downloaded.source.to_string(),
                Some(downloaded.hash),
            ))
        }
    }
}

pub fn plan(root: &Path, what: &str, name: Option<&str>) -> Result<Added, Failed> {
    let (manifest, source, hash) = found(root, what)?;
    let name = name.map_or(manifest.name, str::to_owned);
    let (before, mut document) = edits::config(root)?;
    let plugins = edits::table(document.as_table_mut(), "plugins", "plugins")?;
    if plugins.contains_key(&name) {
        return Err(Failed::new(
            "plugin-already-added",
            &format!("{CONFIG} already has a plugin named {name}"),
            "Remove its [plugins.<name>] table first, or give this one another name with --name.",
        ));
    }
    let mut table = Table::new();
    table.insert("source", value(source.as_str()));
    if let Some(hash) = &hash {
        table.insert("hash", value(hash.as_str()));
    }
    plugins.insert(&name, Item::Table(table));
    Ok(Added {
        name,
        source,
        change: Change {
            file: CONFIG.to_owned(),
            before,
            after: edits::rendered(&document),
        },
    })
}
