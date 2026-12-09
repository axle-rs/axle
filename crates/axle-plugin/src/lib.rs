mod batch;
mod connection;
mod error;
mod manifest;
mod protocol;
mod session;
mod source;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use axle_globwalk::Matcher;
use ignore::WalkBuilder;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use crate::batch::{BATCH, Batch};
use crate::connection::Connection;
pub use crate::error::Error;
pub use crate::manifest::Manifest;
pub use crate::protocol::{
    Answers, Dependency, Described, Discovered, Inferred, Known, Migrated, Outcome, PROTOCOL,
    Published, Publishing, Resolved, Severity, Upgraded, Violation, Written,
};
use crate::protocol::{
    CheckAnswer, DependenciesAnswer, DiscoverAnswer, Initialize, Initialized, Migrate, Projects,
    Publish, SyncAnswer, TasksAnswer,
};
pub use crate::session::{HOOKS, REPORT, Session};
pub use crate::source::{Downloaded, Remote, Source, Store, download, locate, sha256};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const ANSWERS: &str = ".axle/plugins";
const ENVIRONMENTS: [&str; 5] = [
    ".venv",
    "__pycache__",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
];
const DISCOVER: &str = "discover";
const TASKS: &str = "tasks";
const DEPENDENCIES: &str = "dependencies";
const MIGRATE: &str = "migrate";
const PUBLISH: &str = "publish";
pub const SYNC: &str = "sync";
pub const CHECK: &str = "check";
pub const UPGRADE: &str = "upgrade";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    pub name: String,
    pub folder: PathBuf,
    pub settings: Map<String, Value>,
    pub timeout: Duration,
}

#[derive(Debug, Serialize, Deserialize)]
struct Remembered {
    base: String,
    watch: Vec<String>,
    watched: String,
    answers: Answers,
}

#[derive(Debug)]
pub struct Repository {
    root: PathBuf,
    files: OnceLock<Vec<(String, PathBuf)>>,
}

impl Repository {
    #[must_use]
    pub const fn new(root: PathBuf) -> Self {
        Self {
            root,
            files: OnceLock::new(),
        }
    }

    fn files(&self) -> &[(String, PathBuf)] {
        self.files.get_or_init(|| listed(&self.root, true))
    }
}

fn listed(folder: &Path, ignores: bool) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = WalkBuilder::new(folder)
        .standard_filters(ignores)
        .hidden(false)
        .require_git(false)
        .filter_entry(move |entry| {
            !axle_paths::skipped(entry.file_name())
                && (ignores || !ENVIRONMENTS.iter().any(|name| entry.file_name() == *name))
        })
        .build()
        .flatten()
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .filter_map(|entry| {
            let relative = entry.path().strip_prefix(folder).ok()?;
            let name = axle_paths::RelativePath::new(relative).to_string();
            Some((name, entry.path().to_path_buf()))
        })
        .collect();
    found.sort();
    found
}

fn digest<'a>(files: impl Iterator<Item = &'a (String, PathBuf)>) -> String {
    let mut hasher = blake3::Hasher::new();
    for (name, path) in files {
        hasher.update(name.as_bytes());
        hasher.update(&[0]);
        hasher.update(&fs::read(path).unwrap_or_default());
        hasher.update(&[0]);
    }
    hasher.finalize().to_hex().to_string()
}

fn watched(repository: &Repository, watch: &[String]) -> String {
    match Matcher::new(watch.iter().map(String::as_str)) {
        Ok(matcher) if !watch.is_empty() => digest(
            repository
                .files()
                .iter()
                .filter(|(name, _)| matcher.matches(name)),
        ),
        _ => String::new(),
    }
}

fn base(plugin: &Plugin, manifest: &str, known: &[Known]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&PROTOCOL.to_le_bytes());
    hasher.update(env!("CARGO_PKG_VERSION").as_bytes());
    hasher.update(manifest.as_bytes());
    hasher.update(
        Value::Object(plugin.settings.clone())
            .to_string()
            .as_bytes(),
    );
    hasher.update(
        serde_json::to_string(known)
            .expect("known projects always serialize to JSON")
            .as_bytes(),
    );
    hasher.update(plugin.folder.to_string_lossy().as_bytes());
    hasher.update(digest(listed(&plugin.folder, false).iter()).as_bytes());
    hasher.finalize().to_hex().to_string()
}

fn inside(path: &str) -> bool {
    !path.is_empty()
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

fn checked(plugin: &str, known: &[Known], answers: &Answers) -> Result<(), Error> {
    let bad = |doing: &str, reason: String| Error::BadAnswer {
        plugin: plugin.to_owned(),
        doing: doing.to_owned(),
        reason,
    };
    for project in &answers.projects {
        if !inside(&project.folder) {
            return Err(bad(
                "finding projects",
                format!(
                    "the project {} is in {}, which isn't a folder inside the repository",
                    project.name, project.folder
                ),
            ));
        }
    }
    if let Some(file) = answers.lockfiles.iter().find(|file| !inside(file)) {
        return Err(bad(
            "finding projects",
            format!("its lockfile {file} isn't a file inside the repository"),
        ));
    }
    let names: BTreeSet<&str> = known
        .iter()
        .map(|project| project.name.as_str())
        .chain(answers.projects.iter().map(|project| project.name.as_str()))
        .collect();
    for task in &answers.tasks {
        if !names.contains(task.project.as_str()) {
            return Err(bad(
                "adding tasks",
                format!(
                    "the task {} is for {}, a project Axle doesn't know",
                    task.name, task.project
                ),
            ));
        }
    }
    for dependency in &answers.dependencies {
        if let Some(unknown) = [&dependency.from, &dependency.to]
            .into_iter()
            .find(|name| !names.contains(name.as_str()))
        {
            return Err(bad(
                "finding dependencies",
                format!(
                    "{} depends on {}, but Axle doesn't know {unknown}",
                    dependency.from, dependency.to
                ),
            ));
        }
    }
    Ok(())
}

fn manifest(plugin: &Plugin) -> Result<(Manifest, String), Error> {
    let (manifest, text) = Manifest::read(&plugin.name, &plugin.folder)?;
    if manifest.protocol != PROTOCOL {
        return Err(Error::Protocol {
            plugin: plugin.name.clone(),
            version: manifest.protocol,
        });
    }
    Ok((manifest, text))
}

fn started(
    plugin: &Plugin,
    manifest: &Manifest,
    root: &Path,
) -> Result<(Connection, Initialized), Error> {
    let mut connection = Connection::start(&plugin.name, manifest, &plugin.folder, plugin.timeout)?;
    let initialized: Initialized = connection.request(
        "initialize",
        Initialize {
            protocol: PROTOCOL,
            axle: env!("CARGO_PKG_VERSION"),
            root: &root.display().to_string(),
            settings: &plugin.settings,
        },
        "starting",
    )?;
    if initialized.protocol != PROTOCOL {
        return Err(Error::Protocol {
            plugin: plugin.name.clone(),
            version: initialized.protocol,
        });
    }
    Ok((connection, initialized))
}

fn asked(
    plugin: &Plugin,
    manifest: &Manifest,
    root: &Path,
    known: &[Known],
) -> Result<(Answers, Vec<String>), Error> {
    if !manifest.runs() {
        return Ok((Answers::default(), Vec::new()));
    }
    let (mut connection, initialized) = started(plugin, manifest, root)?;
    let can = |capability: &str| initialized.can(capability);
    let mut answers = Answers {
        capabilities: initialized.capabilities.clone(),
        ..Answers::default()
    };
    if can(DISCOVER) {
        let found: DiscoverAnswer =
            connection.request(DISCOVER, Projects { projects: known }, "finding projects")?;
        answers.projects = found.projects;
        answers.lockfiles = found.lockfiles;
    }
    let all: Vec<Known> = known
        .iter()
        .cloned()
        .chain(answers.projects.iter().map(|project| Known {
            name: project.name.clone(),
            folder: project.folder.clone(),
        }))
        .collect();
    if can(TASKS) {
        let found: TasksAnswer =
            connection.request(TASKS, Projects { projects: &all }, "adding tasks")?;
        answers.tasks = found.tasks;
    }
    if can(DEPENDENCIES) {
        let found: DependenciesAnswer = connection.request(
            DEPENDENCIES,
            Projects { projects: &all },
            "finding dependencies",
        )?;
        answers.dependencies = found.dependencies;
    }
    connection.shutdown();
    checked(&plugin.name, known, &answers)?;
    Ok((answers, initialized.watch))
}

pub fn migrate(plugin: &Plugin, root: &Path) -> Result<Option<Migrated>, Error> {
    asked_once(
        plugin,
        root,
        MIGRATE,
        Migrate {
            settings: &plugin.settings,
        },
        "migrating its settings",
    )
}

pub fn publish(
    plugin: &Plugin,
    root: &Path,
    packages: &[Publishing],
    dry_run: bool,
) -> Result<Option<Published>, Error> {
    asked_once(
        plugin,
        root,
        PUBLISH,
        Publish { packages, dry_run },
        "publishing packages",
    )
}

pub fn sync(plugin: &Plugin, root: &Path, projects: &[Described]) -> Result<Vec<Written>, Error> {
    let answer: Option<SyncAnswer> = asked_once(
        plugin,
        root,
        SYNC,
        protocol::Repository { projects },
        "syncing files",
    )?;
    Ok(answer.map_or_default(|answer| answer.files))
}

pub fn upgrade(plugin: &Plugin, root: &Path, projects: &[Described]) -> Result<Upgraded, Error> {
    let answer: Option<Upgraded> = asked_once(
        plugin,
        root,
        UPGRADE,
        protocol::Repository { projects },
        "upgrading the repository",
    )?;
    Ok(answer.unwrap_or_default())
}

pub fn check(
    plugin: &Plugin,
    root: &Path,
    projects: &[Described],
) -> Result<Vec<Violation>, Error> {
    let answer: Option<CheckAnswer> = asked_once(
        plugin,
        root,
        CHECK,
        protocol::Repository { projects },
        "checking the repository",
    )?;
    Ok(answer.map_or_default(|answer| answer.violations))
}

fn asked_once<T: DeserializeOwned>(
    plugin: &Plugin,
    root: &Path,
    method: &str,
    params: impl Serialize,
    doing: &str,
) -> Result<Option<T>, Error> {
    let (manifest, _) = manifest(plugin)?;
    if !manifest.runs() {
        return Ok(None);
    }
    let (mut connection, initialized) = started(plugin, &manifest, root)?;
    let answer = if initialized.can(method) {
        Some(connection.request(method, params, doing)?)
    } else {
        None
    };
    connection.shutdown();
    Ok(answer)
}

pub fn ask(plugin: &Plugin, repository: &Repository, known: &[Known]) -> Result<Answers, Error> {
    let root = repository.root.as_path();
    let (manifest, text) = manifest(plugin)?;
    let base = base(plugin, &text, known);
    let path = root.join(ANSWERS).join(format!("{}.json", plugin.name));
    if let Some(remembered) = fs::read(&path)
        .ok()
        .and_then(|text| serde_json::from_slice::<Remembered>(&text).ok())
        && remembered.base == base
        && remembered.watched == watched(repository, &remembered.watch)
    {
        return Ok(remembered.answers);
    }
    let (answers, watch) = asked(plugin, &manifest, root, known)?;
    let remembered = Remembered {
        base,
        watched: watched(repository, &watch),
        watch,
        answers,
    };
    if let Some(folder) = path.parent()
        && fs::create_dir_all(folder).is_ok()
    {
        let _ = fs::write(
            &path,
            serde_json::to_vec_pretty(&remembered).unwrap_or_default(),
        );
    }
    Ok(remembered.answers)
}
