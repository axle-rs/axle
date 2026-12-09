use std::fmt::Write;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::error::Error;
use crate::manifest::FILE;

const REGISTRY: &str = "https://registry.npmjs.org";
const REGISTRY_VARIABLE: &str = "npm_config_registry";
const PREFIX: &str = "sha256-";
const LIMIT: u64 = 200 * 1024 * 1024;
const UNPACKED: u64 = 1024 * 1024 * 1024;
const ENTRIES: usize = 100_000;
const WAIT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Folder(String),
    Remote(Remote),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Remote {
    Npm { name: String, version: String },
    Url(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    pub source: Remote,
    pub hash: String,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    pub folder: PathBuf,
    pub registry: String,
}

impl Store {
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        let registry = std::env::var(REGISTRY_VARIABLE)
            .ok()
            .filter(|registry| !registry.is_empty())
            .unwrap_or_else(|| REGISTRY.to_owned());
        Self {
            folder,
            registry: registry.trim_end_matches('/').to_owned(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct Version {
    version: String,
    dist: Dist,
}

#[derive(Debug, Deserialize)]
struct Dist {
    tarball: String,
}

impl Source {
    #[must_use]
    pub fn parse(text: &str) -> Self {
        if let Some(package) = text.strip_prefix("npm:") {
            let split = package
                .char_indices()
                .skip(1)
                .find(|(_, character)| *character == '@')
                .map(|(at, _)| at);
            let (name, version) =
                split.map_or((package, ""), |at| (&package[..at], &package[at + 1..]));
            return Self::Remote(Remote::Npm {
                name: name.to_owned(),
                version: version.to_owned(),
            });
        }
        if text.starts_with("https://") || text.starts_with("http://") {
            return Self::Remote(Remote::Url(text.to_owned()));
        }
        Self::Folder(text.to_owned())
    }
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Folder(folder) => f.write_str(folder),
            Self::Remote(remote) => remote.fmt(f),
        }
    }
}

impl std::fmt::Display for Remote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Npm { name, version } if version.is_empty() => write!(f, "npm:{name}"),
            Self::Npm { name, version } => write!(f, "npm:{name}@{version}"),
            Self::Url(url) => f.write_str(url),
        }
    }
}

fn agent(url: &str) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(WAIT))
        .https_only(!on_this_computer(url))
        .tls_config(axle_cache::tls())
        .build()
        .into()
}

fn on_this_computer(url: &str) -> bool {
    ["127.0.0.1", "localhost", "[::1]"].iter().any(|host| {
        url.strip_prefix("http://")
            .and_then(|rest| rest.strip_prefix(host))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
    })
}

fn get(plugin: &str, url: &str) -> Result<Vec<u8>, Error> {
    let failed = |reason: String| Error::Download {
        plugin: plugin.to_owned(),
        url: url.to_owned(),
        reason,
    };
    agent(url)
        .get(url)
        .call()
        .map_err(|error| failed(error.to_string()))?
        .body_mut()
        .with_config()
        .limit(LIMIT)
        .read_to_vec()
        .map_err(|error| failed(error.to_string()))
}

fn resolve(plugin: &str, store: &Store, name: &str, version: &str) -> Result<Version, Error> {
    let wanted = if version.is_empty() {
        "latest"
    } else {
        version
    };
    let url = format!("{}/{}/{wanted}", store.registry, name.replace('/', "%2f"));
    let body = get(plugin, &url)?;
    serde_json::from_slice(&body).map_err(|error| Error::Download {
        plugin: plugin.to_owned(),
        url,
        reason: format!("the registry's answer isn't a package version: {error}"),
    })
}

#[must_use]
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::from(PREFIX), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

fn entries(bytes: &[u8]) -> std::io::Result<Vec<(PathBuf, bool)>> {
    let mut found = Vec::new();
    let mut size = 0;
    walk(bytes, |path, directory, entry| {
        size += entry.size();
        if size > UNPACKED || found.len() >= ENTRIES {
            return Err(std::io::Error::other(
                "it unpacks to more than Axle takes from a plugin",
            ));
        }
        found.push((path, directory));
        Ok(())
    })?;
    Ok(found)
}

fn walk(
    bytes: &[u8],
    mut each: impl FnMut(PathBuf, bool, &mut tar::Entry<'_, GzDecoder<&[u8]>>) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut archive = tar::Archive::new(GzDecoder::new(bytes));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        let path: PathBuf = entry
            .path()?
            .components()
            .filter(|part| *part != Component::CurDir)
            .collect();
        if path.as_os_str().is_empty() {
            continue;
        }
        if kind.is_dir() {
            each(path, true, &mut entry)?;
        } else if kind.is_file() || kind.is_contiguous() || kind.is_gnu_sparse() {
            each(path, false, &mut entry)?;
        }
    }
    Ok(())
}

fn top(entries: &[(PathBuf, bool)]) -> Option<PathBuf> {
    let first = entries.first()?.0.components().next()?;
    entries
        .iter()
        .all(|(path, directory)| {
            path.components().next() == Some(first) && (*directory || path.components().count() > 1)
        })
        .then(|| PathBuf::from(first.as_os_str()))
}

fn unpack(plugin: &str, bytes: &[u8], into: &Path) -> Result<(), Error> {
    let failed = |reason: String| Error::Unpack {
        plugin: plugin.to_owned(),
        reason,
    };
    let entries = entries(bytes).map_err(|error| failed(error.to_string()))?;
    let top = top(&entries);
    for (path, _) in &entries {
        inside(top.as_deref(), path).map_err(failed)?;
    }
    let partial = into.with_extension(format!("partial-{}", std::process::id()));
    let _ = fs::remove_dir_all(&partial);
    if let Err(reason) = written(bytes, top.as_deref(), &partial) {
        let _ = fs::remove_dir_all(&partial);
        return Err(failed(reason));
    }
    match fs::rename(&partial, into) {
        Ok(()) => Ok(()),
        Err(_) if into.join(FILE).is_file() => {
            let _ = fs::remove_dir_all(&partial);
            Ok(())
        }
        Err(error) => {
            let _ = fs::remove_dir_all(&partial);
            Err(failed(error.to_string()))
        }
    }
}

fn inside(top: Option<&Path>, path: &Path) -> Result<PathBuf, String> {
    let inside = top
        .and_then(|top| path.strip_prefix(top).ok())
        .unwrap_or(path);
    if inside
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        Ok(inside.to_path_buf())
    } else {
        Err(format!(
            "{} points outside the plugin's folder",
            path.display()
        ))
    }
}

fn written(bytes: &[u8], top: Option<&Path>, partial: &Path) -> Result<(), String> {
    walk(bytes, |path, directory, entry| {
        let target = partial.join(inside(top, &path).map_err(std::io::Error::other)?);
        if directory {
            fs::create_dir_all(&target)
        } else {
            target.parent().map_or(Ok(()), fs::create_dir_all)?;
            let mut file = fs::File::create(&target)?;
            std::io::copy(entry, &mut file)?;
            #[cfg(unix)]
            executable(&file, entry.header().mode()?)?;
            Ok(())
        }
    })
    .map_err(|error| error.to_string())?;
    if partial.join(FILE).is_file() {
        Ok(())
    } else {
        Err(format!("it has no {FILE}"))
    }
}

#[cfg(unix)]
fn executable(file: &fs::File, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if mode & 0o111 == 0 {
        return Ok(());
    }
    let mut permissions = file.metadata()?.permissions();
    permissions.set_mode(permissions.mode() | 0o111);
    file.set_permissions(permissions)
}

fn fetched(plugin: &str, store: &Store, source: &Remote) -> Result<(Remote, Vec<u8>), Error> {
    match source {
        Remote::Url(url) => Ok((source.clone(), get(plugin, url)?)),
        Remote::Npm { name, version } => {
            let found = resolve(plugin, store, name, version)?;
            let bytes = get(plugin, &found.dist.tarball)?;
            Ok((
                Remote::Npm {
                    name: name.clone(),
                    version: found.version,
                },
                bytes,
            ))
        }
    }
}

pub fn download(plugin: &str, source: &Remote, store: &Store) -> Result<Downloaded, Error> {
    let (source, bytes) = fetched(plugin, store, source)?;
    let hash = sha256(&bytes);
    let folder = store.folder.join(&hash[PREFIX.len()..]);
    if !folder.join(FILE).is_file() {
        unpack(plugin, &bytes, &folder)?;
    }
    Ok(Downloaded {
        source,
        hash,
        folder,
    })
}

pub fn locate(
    plugin: &str,
    source: &Source,
    hash: Option<&str>,
    root: &Path,
    store: Option<&Store>,
) -> Result<PathBuf, Error> {
    let remote = match source {
        Source::Folder(folder) => return Ok(root.join(folder)),
        Source::Remote(remote) => remote,
    };
    let Some(expected) = hash.filter(|hash| {
        hash.strip_prefix(PREFIX).is_some_and(|hex| {
            hex.len() == 64
                && hex
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        })
    }) else {
        return Err(Error::NoHash {
            plugin: plugin.to_owned(),
        });
    };
    let store = store.ok_or_else(|| Error::Download {
        plugin: plugin.to_owned(),
        url: source.to_string(),
        reason: "Axle can't tell where the user's cache folder is".to_owned(),
    })?;
    let folder = store.folder.join(&expected[PREFIX.len()..]);
    if folder.join(FILE).is_file() {
        return Ok(folder);
    }
    let (_, bytes) = fetched(plugin, store, remote)?;
    let found = sha256(&bytes);
    if found != expected {
        return Err(Error::WrongHash {
            plugin: plugin.to_owned(),
            expected: expected.to_owned(),
            found,
        });
    }
    unpack(plugin, &bytes, &folder)?;
    Ok(folder)
}
