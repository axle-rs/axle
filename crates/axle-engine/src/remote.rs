use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axle_cache::{
    AZURE_SCHEME, Azure, Bucket, Container, Failure, Folder, Http, Remote, Removed, S3, Store,
    valid_team,
};
use serde::{Deserialize, Serialize};
use toml_edit::value;

use crate::caching::RemoteSettings;
use crate::edits::{self, CONFIG, Change};
use crate::failed::Failed;

const FOLDER_VARIABLE: &str = "AXLE_CONFIG_DIR";
const TOKENS: &str = "tokens.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Server,
    Bucket,
    Container,
    Folder,
}

#[must_use]
pub fn kind(url: &str) -> Kind {
    if url.starts_with("http://") || url.starts_with("https://") {
        Kind::Server
    } else if url.starts_with("s3://") {
        Kind::Bucket
    } else if url.starts_with(AZURE_SCHEME) {
        Kind::Container
    } else {
        Kind::Folder
    }
}

#[must_use]
pub fn key(url: &str) -> &str {
    url.trim_end_matches('/')
}

fn store(settings: &RemoteSettings) -> Result<Arc<dyn Store>, Failed> {
    let url = &settings.url.value;
    Ok(match kind(url) {
        Kind::Server => Arc::new(Http::new(
            url,
            &settings.team,
            settings.token.clone(),
            settings.timeout,
        )),
        Kind::Bucket => {
            let bucket = Bucket::new(url, settings.timeout, |name| std::env::var(name).ok())
                .map_err(|reason| {
                Failed::new(
                    "invalid-value",
                    &format!("the remote cache at {url} can't be used: {reason}"),
                    "Use s3://<bucket>/<prefix>, with AWS_ENDPOINT_URL for a service other than AWS.",
                )
            })?;
            Arc::new(S3::new(Arc::new(bucket), &settings.team))
        }
        Kind::Container => {
            let container = Container::new(url, settings.timeout, |name| std::env::var(name).ok())
                .map_err(|reason| {
                    Failed::new(
                        "invalid-value",
                        &format!("the remote cache at {url} can't be used: {reason}"),
                        "Use azure://<account>/<container>/<prefix>, with AZURE_STORAGE_ENDPOINT for a service other than Azure.",
                    )
                })?;
            Arc::new(Azure::new(Arc::new(container), &settings.team))
        }
        Kind::Folder if url.contains("://") => {
            return Err(Failed::new(
                "invalid-value",
                &format!("the remote cache at {url} can't be used: Axle doesn't know its scheme"),
                "Use https://, http://, s3://, azure:// or a folder.",
            ));
        }
        Kind::Folder => Arc::new(Folder::new(
            Path::new(url),
            &settings.team,
            settings.timeout,
        )),
    })
}

pub fn open(settings: &RemoteSettings) -> Result<Remote, Failed> {
    Ok(Remote::new(
        store(settings)?,
        settings.keys.clone(),
        settings.mode,
    ))
}

pub fn clean(settings: &RemoteSettings, older_than: Option<Duration>) -> Result<Removed, Failed> {
    let url = key(&settings.url.value);
    store(settings)?
        .clean(older_than)
        .map_err(|failure| match failure {
            Failure::ReadOnly => Failed::new(
                "remote-cache-clean-read-only",
                &format!("the token may only read from the remote cache at {url}, so it can't remove entries"),
                "Use a token whose access is rw, such as the one CI uploads with.",
            ),
            failure => Failed::new(
                "remote-cache-clean-failed",
                &format!("the remote cache at {url} couldn't be cleaned: {failure}"),
                "Check the address and the credentials, then run axle cache clean --remote again.",
            ),
        })
}

#[must_use]
fn folder(variable: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name: &str| variable(name).filter(|value| !value.is_empty());
    if let Some(folder) = set(FOLDER_VARIABLE) {
        return Some(PathBuf::from(folder));
    }
    if cfg!(windows) {
        return set("APPDATA").map(|folder| Path::new(&folder).join("axle"));
    }
    let home = set("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|home| {
            home.join("Library")
                .join("Application Support")
                .join("axle")
        });
    }
    set("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| home.map(|home| home.join(".config")))
        .map(|folder| folder.join("axle"))
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tokens {
    format_version: u32,
    tokens: BTreeMap<String, String>,
}

#[derive(Debug)]
pub struct Saved {
    path: PathBuf,
}

fn no_folder() -> Failed {
    Failed::new(
        "file-not-written",
        &"Axle can't tell where the user's configuration folder is",
        "Set AXLE_CONFIG_DIR to a folder for Axle's settings.",
    )
}

impl Saved {
    pub fn new(variable: impl Fn(&str) -> Option<String>) -> Result<Self, Failed> {
        let folder = folder(variable).ok_or_else(no_folder)?;
        Ok(Self {
            path: folder.join(TOKENS),
        })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read(&self) -> Tokens {
        fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    #[must_use]
    pub fn token(&self, url: &str) -> Option<String> {
        self.read().tokens.remove(key(url))
    }

    pub fn save(&self, url: &str, token: &str) -> Result<(), Failed> {
        let mut tokens = self.read();
        tokens.format_version = 1;
        tokens.tokens.insert(key(url).to_owned(), token.to_owned());
        self.write(&tokens)
    }

    pub fn forget(&self, url: &str) -> Result<bool, Failed> {
        let mut tokens = self.read();
        let removed = tokens.tokens.remove(key(url)).is_some();
        if removed {
            self.write(&tokens)?;
        }
        Ok(removed)
    }

    fn write(&self, tokens: &Tokens) -> Result<(), Failed> {
        let failed = |error: io::Error| {
            Failed::new(
                "file-not-written",
                &format!("{} couldn't be written: {error}", self.path.display()),
                "Check that the folder can be written, or choose another with AXLE_CONFIG_DIR.",
            )
        };
        let folder = self.path.parent().ok_or_else(no_folder)?;
        fs::create_dir_all(folder).map_err(failed)?;
        let temporary = folder.join(format!("{TOKENS}.{}", std::process::id()));
        let bytes = serde_json::to_vec_pretty(tokens).expect("tokens always serialize to JSON");
        let written = private(&temporary)
            .and_then(|mut file| file.write_all(&bytes))
            .and_then(|()| fs::rename(&temporary, &self.path));
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        written.map_err(failed)
    }
}

fn private(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

#[derive(Debug)]
pub struct Linked {
    pub url: String,
    pub team: Option<String>,
    pub change: Change,
}

pub fn link(root: &Path, url: &str, team: Option<&str>, reports: bool) -> Result<Linked, Failed> {
    if url.trim().is_empty() {
        return Err(Failed::new(
            "invalid-value",
            &"the remote cache's address is empty",
            "Give the address of an axle-server, s3://bucket/prefix, azure://account/container/prefix or a shared folder.",
        ));
    }
    if let Some(team) = team
        && !valid_team(team)
    {
        return Err(invalid_team(team));
    }
    let (before, mut document) = edits::config(root)?;
    let cache = edits::table(document.as_table_mut(), "cache", "cache")?;
    let remote = edits::table(cache, "remote", "cache.remote")?;
    remote.set_implicit(false);
    remote.insert("url", value(key(url)));
    if let Some(team) = team {
        remote.insert("team", value(team));
    }
    if reports {
        remote.insert("reports", value(true));
    }
    Ok(Linked {
        url: key(url).to_owned(),
        team: team.map(str::to_owned),
        change: Change {
            file: CONFIG.to_owned(),
            before,
            after: edits::rendered(&document),
        },
    })
}

pub fn unlink(root: &Path) -> Result<Option<(String, Change)>, Failed> {
    let (before, mut document) = edits::config(root)?;
    let Some(cache) = document
        .get_mut("cache")
        .and_then(toml_edit::Item::as_table_like_mut)
    else {
        return Ok(None);
    };
    let Some(remote) = cache.remove("remote") else {
        return Ok(None);
    };
    let url = remote
        .get("url")
        .and_then(toml_edit::Item::as_str)
        .unwrap_or_default()
        .to_owned();
    if cache.is_empty() {
        document.remove("cache");
    }
    Ok(Some((
        url,
        Change {
            file: CONFIG.to_owned(),
            before,
            after: edits::rendered(&document),
        },
    )))
}

#[must_use]
pub fn invalid_team(team: &str) -> Failed {
    Failed::new(
        "invalid-value",
        &format!("the remote cache's team \"{team}\" isn't a valid name"),
        "Use lowercase letters, digits, '-', '_' and '.', up to 64 characters, not starting or ending with '.' and not a Windows device name such as con or nul. For example: web.",
    )
}
