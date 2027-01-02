use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use axle_cache::{Cache, Entry, Keys, Limits, Mode, Outputs, Remote, Snapshot, Stored, Watch};
use axle_config::{Config, FROM_ROOT, Source, Sourced};
use axle_frameworks::Framework;
use axle_hash::{
    Context, Extra, Files, Footprint, Hash, Inputs, Lockfile, Pending, Reader, Runtime,
};
use axle_repository::Workspace;
use axle_run::{CacheSource, Checked, Line, Notice, Saved};
use axle_task_graph::{Plan, ROOT, Request, Task, TaskKind};

use crate::edits::GITIGNORE;
use crate::failed::Failed;
use crate::footprints::Footprints;
use crate::{commands, compare};

const PATIENCE: Duration = Duration::from_secs(30);

const PASSED_ON: [&str; 44] = [
    "PATH",
    "PATHEXT",
    "HOME",
    "USER",
    "USERNAME",
    "LOGNAME",
    "USERPROFILE",
    "USERDOMAIN",
    "SHELL",
    "TMP",
    "TEMP",
    "TMPDIR",
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "CommonProgramFiles",
    "CommonProgramFiles(x86)",
    "CommonProgramW6432",
    "HOMEDRIVE",
    "HOMEPATH",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "LANG",
    "LC_*",
    "TERM",
    "COLORTERM",
    "TZ",
    "CI",
    "NO_COLOR",
    "FORCE_COLOR",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "SSH_AUTH_SOCK",
];
const NODE_VERSION: &str = "node.json";

#[derive(Debug)]
pub struct Settings {
    pub mode: Mode,
    pub strict: bool,
    pub folder: Option<Sourced<PathBuf>>,
    pub limits: Limits,
    pub remote: Option<RemoteSettings>,
    pub footprints: Option<BTreeMap<String, Footprint>>,
}

#[derive(Debug, Clone)]
pub struct RemoteSettings {
    pub url: Sourced<String>,
    pub team: String,
    pub mode: Mode,
    pub token: Option<String>,
    pub keys: Keys,
    pub timeout: Duration,
}

#[derive(Debug, Default)]
pub struct Prepared {
    pub tasks: Vec<Planned>,
    pub cache: Option<Cache>,
    pub remote: Option<Remote>,
    pub environments: Option<Vec<Vec<(String, String)>>>,
    pub left_out: Vec<Vec<String>>,
    pub warnings: Vec<Notice>,
    pub footprints: Option<Arc<Footprints>>,
    pub(crate) known: HashMap<String, Hash>,
    pub(crate) reader: Option<Reader>,
}

#[derive(Debug, Default)]
pub struct Planned {
    pub(crate) inputs: Option<Inputs>,
    pub(crate) hash: Option<Hash>,
    pub cached: bool,
    pub(crate) id: String,
    pub(crate) pending: Option<Pending>,
    settled: OnceLock<Option<(Inputs, Hash)>>,
    pub(crate) declared: Option<Vec<String>>,
    pub(crate) folder: String,
    pub(crate) skip: Vec<String>,
}

#[derive(Debug)]
pub struct Hook {
    root: PathBuf,
    cache: Option<Cache>,
    remote: Option<Remote>,
    tasks: Vec<Planned>,
    snapshots: Mutex<Vec<Option<Snapshot>>>,
    known: Mutex<HashMap<String, Hash>>,
    reader: Option<Reader>,
    footprints: Option<Arc<Footprints>>,
}

pub fn open(settings: &Settings) -> Result<Option<Cache>, Notice> {
    let mode = settings.mode;
    let remote = settings
        .remote
        .as_ref()
        .is_some_and(|remote| remote.mode.read || remote.mode.write);
    if !mode.read && !mode.write && !remote {
        return Ok(None);
    }
    let without = |failed: Failed| {
        Notice::new(
            failed.code,
            &format!("{}, so this run goes on without the cache", failed.message),
            failed.hint,
        )
    };
    let folder = folder(settings).map_err(without)?;
    Cache::open(&folder, mode)
        .map(|cache| Some(cache.unpacking_at_most(settings.limits.size)))
        .map_err(|error| without(error.into()))
}

#[must_use]
pub fn no_folder() -> Failed {
    Failed::new(
        "cache-folder-unusable",
        &"Axle can't tell where the user's cache folder is",
        "Set dir under [cache] in axle.toml, or AXLE_CACHE_DIR, to the folder the cache should use.",
    )
}

pub fn folder(settings: &Settings) -> Result<PathBuf, Failed> {
    let found = settings.folder.as_ref().ok_or_else(no_folder)?;
    if matches!(found.from, Source::File { .. }) && fresh(&found.value) {
        ignored(&found.value);
    }
    Ok(found.value.clone())
}

fn fresh(folder: &Path) -> bool {
    match fs::read_dir(folder) {
        Ok(mut entries) => entries.all(|entry| {
            entry.is_ok_and(|entry| {
                let name = entry.file_name();
                axle_cache::OWN_FILES
                    .iter()
                    .chain(&[NODE_VERSION])
                    .any(|own| name == **own)
            })
        }),
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

pub fn ignored(folder: &Path) {
    let file = folder.join(GITIGNORE);
    if !file.exists() {
        let _ = fs::create_dir_all(folder);
        let _ = fs::write(file, "*\n");
    }
}

fn notice(error: impl Into<Failed>) -> Notice {
    error.into().into()
}

fn matches(pattern: &str, name: &str) -> bool {
    let same = |left: &str, right: &str| {
        if cfg!(windows) {
            left.eq_ignore_ascii_case(right)
        } else {
            left == right
        }
    };
    match pattern.strip_suffix('*') {
        Some(prefix) => name
            .get(..prefix.len())
            .is_some_and(|start| same(start, prefix)),
        None => same(pattern, name),
    }
}

fn picked<'a>(
    environment: &'a [(String, String)],
    patterns: &[&str],
) -> impl Iterator<Item = &'a (String, String)> {
    environment
        .iter()
        .filter(move |(name, _)| patterns.iter().any(|pattern| matches(pattern, name)))
}

struct Sources<'a> {
    workspace: &'a Workspace,
    config: &'a Config,
    environment: Vec<(String, String)>,
    frameworks: HashMap<&'a str, Vec<&'static Framework>>,
}

impl Sources<'_> {
    fn frameworks(&self, task: &Task) -> &[&'static Framework] {
        self.frameworks
            .get(task.id.package.as_str())
            .map_or(&[], Vec::as_slice)
    }

    fn hashed(&self, task: &Task) -> BTreeMap<String, String> {
        let names: Vec<&str> = self
            .config
            .global_env
            .iter()
            .chain(task.config.env())
            .map(String::as_str)
            .collect();
        let mut hashed: BTreeMap<String, String> =
            picked(&self.environment, &names).cloned().collect();
        hashed.extend(axle_frameworks::variables(
            self.frameworks(task),
            self.environment.iter().cloned(),
        ));
        hashed.extend(
            task.config
                .set_env
                .iter()
                .map(|(name, value)| (name.clone(), value.value.clone())),
        );
        hashed
    }

    fn passed(&self, task: &Task, hashed: &BTreeMap<String, String>) -> Vec<(String, String)> {
        let mut names: Vec<&str> = PASSED_ON.to_vec();
        names.extend(
            self.config
                .global_pass_through_env
                .iter()
                .chain(task.config.pass_through_env())
                .map(String::as_str),
        );
        let mut passed: BTreeMap<String, String> =
            picked(&self.environment, &names).cloned().collect();
        passed.extend(
            hashed
                .iter()
                .map(|(name, value)| (name.clone(), value.clone())),
        );
        passed.into_iter().collect()
    }

    fn extra(&self, task: &Task, outputs: &HashMap<String, String>) -> Result<Extra, Failed> {
        let frameworks = self.frameworks(task);
        let folder = task.folder.as_str();
        let files = axle_frameworks::env_files(frameworks, &self.workspace.root.join(folder))
            .map_err(|error| {
                Failed::from(axle_hash::Error::Read {
                    file: folder.to_owned(),
                    reason: error.to_string(),
                })
            })?
            .into_iter()
            .map(|file| task.folder.join(&file))
            .collect();
        Ok(Extra {
            env: self.hashed(task),
            files,
            commands: task.inputs.as_ref().map_or_default(|inputs| {
                inputs
                    .commands
                    .iter()
                    .filter_map(|command| Some((command.clone(), outputs.get(command)?.clone())))
                    .collect()
            }),
        })
    }

    fn extras(&self, plan: &Plan, strict: bool) -> Result<Vec<Extra>, Failed> {
        let outputs = self.command_outputs(plan, strict)?;
        plan.tasks
            .iter()
            .map(|task| self.extra(task, &outputs))
            .collect()
    }

    fn command_outputs(
        &self,
        plan: &Plan,
        strict: bool,
    ) -> Result<HashMap<String, String>, Failed> {
        let mut commands: Vec<&str> = plan
            .tasks
            .iter()
            .filter(|task| task.kind != TaskKind::LongRunning)
            .filter_map(|task| task.inputs.as_ref())
            .flat_map(|inputs| inputs.commands.iter().map(String::as_str))
            .collect();
        commands.sort_unstable();
        commands.dedup();
        if commands.is_empty() {
            return Ok(HashMap::new());
        }
        let environment: Option<Vec<(String, String)>> = strict.then(|| {
            let mut names: Vec<&str> = PASSED_ON.to_vec();
            names.extend(
                self.config
                    .global_pass_through_env
                    .iter()
                    .chain(&self.config.global_env)
                    .map(String::as_str),
            );
            picked(&self.environment, &names).cloned().collect()
        });
        commands::outputs(&self.workspace.root, &commands, environment.as_deref())
    }

    fn skip(&self, task: &Task) -> Vec<String> {
        let own = task.folder.as_str();
        let folder = watched(task);
        let inside = |path: &str| axle_paths::inside(path, folder).is_some();
        let mut skip: Vec<String> = self
            .workspace
            .packages
            .iter()
            .map(|package| package.path.as_str())
            .filter(|path| *path != own && *path != "." && inside(path))
            .map(str::to_owned)
            .collect();
        for framework in self.frameworks(task) {
            skip.extend(
                framework
                    .cache_folders
                    .iter()
                    .map(|cache| task.folder.join(cache)),
            );
        }
        skip
    }
}

fn frameworks<'a>(
    workspace: &'a Workspace,
    config: &Config,
) -> HashMap<&'a str, Vec<&'static Framework>> {
    if !config.framework_env {
        return HashMap::new();
    }
    let detect = |ranges: &[(String, String)]| {
        axle_frameworks::detect(ranges.iter().map(|(name, _)| name.as_str()))
    };
    workspace
        .packages
        .iter()
        .map(|package| (package.name.as_str(), detect(&package.ranges)))
        .chain([(ROOT, detect(&workspace.root_ranges))])
        .collect()
}

fn lockfile(
    workspace: &Workspace,
    warnings: &mut Vec<Notice>,
) -> Option<(&'static str, Option<Vec<BTreeSet<String>>>)> {
    let file = workspace
        .package_manager
        .lockfiles()
        .iter()
        .find(|file| workspace.root.join(file).is_file())?;
    let read = fs::read(workspace.root.join(file))
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            let text = String::from_utf8_lossy(&bytes);
            axle_lockfiles::read(file, &text, &compare::importers(workspace))
                .map_err(|error| error.to_string())
        });
    match read {
        Ok(lockfile) => Some((file, Some(lockfile.uses))),
        Err(reason) => {
            warnings.push(Notice::new(
                "lockfile-unreadable",
                &format!(
                    "Axle couldn't read {file}, so a change to it misses every task: {reason}"
                ),
                "Update Axle, or check that the lockfile isn't damaged.",
            ));
            Some((file, None))
        }
    }
}

pub fn prepare(
    workspace: &Workspace,
    config: &Config,
    plan: &Plan,
    request: &Request,
    arguments: &[String],
    settings: &Settings,
) -> Result<Prepared, Failed> {
    let mut prepared = Prepared::default();
    let sources = Sources {
        workspace,
        config,
        environment: environment(),
        frameworks: frameworks(workspace, config),
    };
    let full;
    let hashed_plan = if request.only {
        let mut whole = request.clone();
        whole.only = false;
        full = axle_task_graph::plan(workspace, config, &whole).map_err(Failed::from)?;
        &full
    } else {
        plan
    };
    let files = axle_hash::files(&workspace.root).map_err(Failed::from)?;
    let lockfile = lockfile(workspace, &mut prepared.warnings);
    let runtime = runtime(workspace, settings);
    let context = Context {
        workspace,
        files: &files,
        lockfile: lockfile.as_ref().map(|(file, uses)| Lockfile {
            file,
            uses: uses.as_deref(),
        }),
        runtime: &runtime,
        arguments,
        footprints: settings.footprints.as_ref(),
    };
    let extras = sources.extras(hashed_plan, settings.strict)?;
    let found = axle_hash::footprinted(&context, hashed_plan, &extras).map_err(Failed::from)?;
    let mut declared = by_id(hashed_plan, found.declared);
    let found = found.inputs;
    let mut footprints = settings
        .footprints
        .as_ref()
        .map(|_| Footprints::new(&workspace.root, hashable(&files, &context)));
    let mut pending = by_id(hashed_plan, axle_hash::pending(hashed_plan));
    prepared.reader = Some(files.reader());
    let mut by_task = by_id(hashed_plan, found);
    let cache = match open(settings) {
        Ok(cache) => cache,
        Err(notice) => {
            prepared.warnings.push(notice);
            None
        }
    };
    let mut environments = Vec::with_capacity(plan.tasks.len());
    for (task, inputs) in &by_task {
        if !pending.contains_key(task) {
            prepared.known.insert(task.clone(), inputs.hash());
        }
    }
    for task in &plan.tasks {
        let id = task.id.to_string();
        let hashed = sources.hashed(task);
        let passed = sources.passed(task, &hashed);
        prepared.left_out.push(
            sources
                .environment
                .iter()
                .filter(|(name, _)| !passed.iter().any(|(kept, _)| kept == name))
                .map(|(name, _)| name.clone())
                .collect(),
        );
        environments.push(passed);
        if let Some(footprints) = &mut footprints {
            footprints.follow(&id, by_task.get(&id).zip(declared.remove(&id)));
        }
        let found = (by_task.remove(&id), pending.remove(&id));
        prepared
            .tasks
            .push(planned(task, id, found, &sources, cache.is_some()));
    }
    prepared.environments = settings.strict.then_some(environments);
    prepared.remote = match (&cache, &settings.remote) {
        (Some(_), Some(found)) => Some(crate::remote::open(found)?),
        _ => None,
    };
    prepared.cache = cache;
    prepared.footprints = footprints.map(Arc::new);
    Ok(prepared)
}

fn hashable(files: &Files, context: &Context<'_>) -> HashSet<String> {
    let read = context
        .lockfile
        .filter(|lockfile| lockfile.uses.is_some())
        .map(|lockfile| lockfile.file);
    files
        .entries()
        .iter()
        .map(|(path, _)| path.as_str())
        .filter(|path| {
            Some(*path) != read
                && !context
                    .workspace
                    .plugin_lockfiles
                    .iter()
                    .any(|lockfile| lockfile.file == *path)
        })
        .map(str::to_owned)
        .collect()
}

fn environment() -> Vec<(String, String)> {
    std::env::vars_os()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

fn runtime(workspace: &Workspace, settings: &Settings) -> Runtime {
    let node = which::which("node").ok().and_then(|program| {
        let remembered = settings
            .folder
            .as_ref()
            .map(|folder| folder.value.join(NODE_VERSION));
        axle_hash::node_version(&program, remembered.as_deref())
    });
    Runtime::new(&workspace.package_manager.to_string(), node)
}

fn planned(
    task: &Task,
    id: String,
    (inputs, pending): (Option<Inputs>, Option<Pending>),
    sources: &Sources<'_>,
    caching: bool,
) -> Planned {
    Planned {
        hash: inputs
            .as_ref()
            .filter(|_| pending.is_none())
            .map(Inputs::hash),
        id,
        pending,
        settled: OnceLock::new(),
        cached: caching && inputs.is_some() && task.kind == TaskKind::Script && task.config.cache(),
        inputs,
        declared: declared(task),
        folder: watched(task).to_owned(),
        skip: sources.skip(task),
    }
}

#[must_use]
pub fn status(prepared: &Prepared, place: usize) -> &'static str {
    let task = &prepared.tasks[place];
    match (&prepared.cache, task.hash()) {
        (Some(cache), Some(hash)) if task.cached && cache.contains(hash) => "hit",
        (Some(_), Some(_)) if task.cached => "miss",
        (Some(_), None) if task.cached && task.pending.is_some() => "after-dependencies",
        _ => "off",
    }
}

pub fn settle_all(prepared: &mut Prepared, root: &Path) -> Result<(), Failed> {
    let Some(reader) = prepared.reader else {
        return Ok(());
    };
    for task in &prepared.tasks {
        task.settle(root, reader, &mut prepared.known)
            .map_err(Failed::from)?;
    }
    Ok(())
}

impl Planned {
    pub fn inputs(&self) -> Option<&Inputs> {
        match self.settled.get() {
            Some(settled) => settled.as_ref().map(|(inputs, _)| inputs),
            None => self.inputs.as_ref(),
        }
    }

    pub fn hash(&self) -> Option<&Hash> {
        match self.settled.get() {
            Some(settled) => settled.as_ref().map(|(_, hash)| hash),
            None => self.hash.as_ref(),
        }
    }

    fn settle(
        &self,
        root: &Path,
        reader: Reader,
        known: &mut HashMap<String, Hash>,
    ) -> Result<(), axle_hash::Error> {
        let (Some(pending), Some(inputs)) = (&self.pending, &self.inputs) else {
            return Ok(());
        };
        if self.settled.get().is_some() {
            return Ok(());
        }
        let settled = axle_hash::settle(root, reader, inputs, pending, known)?;
        let hash = settled.hash();
        known.insert(self.id.clone(), hash.clone());
        let _ = self.settled.set(Some((settled, hash)));
        Ok(())
    }
}

#[must_use]
pub fn evict(cache: &Cache, limits: Limits) -> Option<Notice> {
    cache.evict(limits, SystemTime::now()).err().map(notice)
}

impl Hook {
    pub fn new(root: &Path, cache: Option<Cache>, prepared: &mut Prepared) -> Self {
        let tasks = std::mem::take(&mut prepared.tasks);
        let count = tasks.len();
        Self {
            root: root.to_path_buf(),
            cache,
            remote: prepared.remote.take(),
            tasks,
            snapshots: Mutex::new((0..count).map(|_| None).collect()),
            known: Mutex::new(std::mem::take(&mut prepared.known)),
            reader: prepared.reader,
            footprints: prepared.footprints.clone(),
        }
    }

    fn settled(&self, place: usize) -> Option<Notice> {
        let task = &self.tasks[place];
        let (Some(reader), Some(_)) = (self.reader, &task.pending) else {
            return None;
        };
        let mut known = self.known.lock().ok()?;
        task.settle(&self.root, reader, &mut known)
            .err()
            .map(notice)
    }

    pub const fn cache(&self) -> Option<&Cache> {
        self.cache.as_ref()
    }

    pub fn footprints(&self) -> Option<&Footprints> {
        self.footprints.as_deref()
    }

    pub fn finish(&self) -> Vec<Notice> {
        self.remote
            .as_ref()
            .map_or_else(Vec::new, |remote| remote.finish(PATIENCE))
    }

    fn stores(&self) -> bool {
        self.cache.as_ref().is_some_and(|cache| cache.mode().write)
            || self
                .remote
                .as_ref()
                .is_some_and(|remote| remote.mode().write)
    }

    fn fetched(&self, cache: &Cache, hash: &Hash) -> Result<Option<Checked>, Option<Notice>> {
        let Some(remote) = &self.remote else {
            return Ok(None);
        };
        let Some(bytes) = remote.get(hash)? else {
            return Ok(None);
        };
        cache
            .import(&self.root, hash, &bytes)
            .map(|entry| Some(found(entry, CacheSource::Remote)))
            .map_err(|error| {
                Some(match error {
                    axle_cache::Error::Damaged { reason, .. } => axle_cache::entry_refused(&reason),
                    error => notice(error),
                })
            })
    }

    fn upload(&self, cache: &Cache, stored: &Stored<'_>) -> Result<bool, axle_cache::Error> {
        let Some(remote) = self.remote.as_ref().filter(|remote| remote.mode().write) else {
            return Ok(false);
        };
        let hash = stored.inputs.hash();
        let entry = match cache.bytes(&hash).filter(|_| cache.mode().write) {
            Some(entry) => entry,
            None => cache.pack(&self.root, stored)?,
        };
        Ok(remote.upload(&hash, entry))
    }

    pub fn tasks(&self) -> &[Planned] {
        &self.tasks
    }

    fn snapshot(&self, task: &Planned) -> Result<Snapshot, axle_cache::Error> {
        axle_cache::snapshot(Watch {
            root: &self.root,
            folder: &task.folder,
            skip: &task.skip,
            outputs: task.declared.as_deref().unwrap_or_default(),
        })
    }

    fn hit(cache: &Cache, root: &Path, entry: Entry) -> Result<Checked, axle_cache::Error> {
        if !cache.in_place(root, &entry) {
            cache.restore(root, &entry)?;
        }
        Ok(found(entry, CacheSource::Local))
    }

    fn keep(&self, place: usize, snapshot: Option<Snapshot>) {
        if let Ok(mut snapshots) = self.snapshots.lock() {
            snapshots[place] = snapshot;
        }
    }
}

impl axle_run::Cache for Hook {
    fn hash(&self, place: usize) -> Option<String> {
        self.settled(place);
        self.tasks[place].hash().map(ToString::to_string)
    }

    fn exclusive(&self, place: usize) -> bool {
        let task = &self.tasks[place];
        task.cached && task.declared.is_none() && self.stores()
    }

    fn check(&self, place: usize) -> Checked {
        let mut warning = self.settled(place);
        let Some(cache) = &self.cache else {
            return Checked::Off;
        };
        let task = &self.tasks[place];
        let Some(hash) = task.hash().filter(|_| task.cached) else {
            return Checked::Miss(warning);
        };
        match cache.find(hash) {
            Ok(Some(entry)) => match Self::hit(cache, &self.root, entry) {
                Ok(hit) => return hit,
                Err(error) => {
                    if matches!(
                        error,
                        axle_cache::Error::Damaged { .. } | axle_cache::Error::TooLarge { .. }
                    ) {
                        cache.remove(hash);
                    }
                    warning = Some(notice(error));
                }
            },
            Ok(None) => match self.fetched(cache, hash) {
                Ok(Some(hit)) => return hit,
                Ok(None) => {}
                Err(notice) => warning = warning.or(notice),
            },
            Err(error) => {
                cache.remove(hash);
                warning = Some(notice(error));
            }
        }
        if !self.stores() {
            return Checked::Miss(warning);
        }
        match self.snapshot(task) {
            Ok(snapshot) => self.keep(place, Some(snapshot)),
            Err(error) => warning = warning.or_else(|| Some(notice(error))),
        }
        Checked::Miss(warning)
    }

    fn store(&self, place: usize, log: &[Line], duration: Duration) -> Saved {
        let warned = |notice: Notice| Saved {
            stored: None,
            notice: Some(notice),
        };
        let Some(cache) = &self.cache else {
            return Saved::default();
        };
        if self
            .footprints
            .as_ref()
            .is_some_and(|footprints| !footprints.stores(place))
        {
            return Saved::default();
        }
        let task = &self.tasks[place];
        let Some(inputs) = task.inputs() else {
            return Saved::default();
        };
        let before = self
            .snapshots
            .lock()
            .ok()
            .and_then(|mut snapshots| snapshots.get_mut(place)?.take());
        let Some(before) = before else {
            return Saved::default();
        };
        let after = match self.snapshot(task) {
            Ok(after) => after,
            Err(error) => return warned(notice(error)),
        };
        let declared: Option<Vec<&str>> = task
            .declared
            .as_ref()
            .map(|globs| globs.iter().map(String::as_str).collect());
        let files: BTreeSet<String> = inputs.files.keys().cloned().collect();
        let outputs: Outputs =
            match axle_cache::outputs(&task.folder, declared.as_deref(), &files, &before, &after) {
                Ok(outputs) => outputs,
                Err(error) => return warned(notice(error)),
            };
        if !outputs.changed_inputs.is_empty() {
            return warned(changed_its_inputs(&outputs.changed_inputs));
        }
        let stored = Stored {
            inputs,
            outputs: &outputs,
            log,
            duration,
        };
        let saved = cache
            .store(&self.root, &stored)
            .and_then(|()| self.upload(cache, &stored));
        match saved {
            Ok(remote) => Saved {
                stored: (cache.mode().write || remote).then_some(axle_run::Stored { remote }),
                notice: None,
            },
            Err(error) => warned(notice(error)),
        }
    }
}

fn changed_its_inputs(files: &[String]) -> Notice {
    let shown: Vec<&str> = files.iter().take(3).map(String::as_str).collect();
    let more = match files.len() - shown.len() {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    Notice::new(
        "task-changed-its-inputs",
        &format!(
            "it changed its own inputs, so its result isn't stored: {}{more}",
            shown.join(", ")
        ),
        "Run the task that changes these files before the others, such as a formatter, or set cache = false for it in axle.toml.",
    )
}

fn rooted(task: &Task) -> bool {
    task.config.outputs().is_some_and(|globs| {
        globs
            .iter()
            .any(|glob| glob.trim_start_matches('!').starts_with(FROM_ROOT))
    })
}

fn watched(task: &Task) -> &str {
    if rooted(task) {
        "."
    } else {
        task.folder.as_str()
    }
}

fn declared(task: &Task) -> Option<Vec<String>> {
    if rooted(task) {
        task.config.outputs_from_root(task.folder.as_str())
    } else {
        task.config.outputs().map(<[String]>::to_vec)
    }
}

fn by_id<T>(plan: &Plan, values: Vec<Option<T>>) -> HashMap<String, T> {
    plan.tasks
        .iter()
        .zip(values)
        .filter_map(|(task, value)| value.map(|value| (task.id.to_string(), value)))
        .collect()
}

fn found(entry: Entry, source: CacheSource) -> Checked {
    Checked::Hit {
        saved: Duration::from_millis(entry.meta.duration_ms),
        log: entry.log,
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn matches_names_and_prefixes_as_the_platform_treats_variable_names() {
        assert!(matches("API_URL", "API_URL"));
        assert!(matches("VITE_*", "VITE_TITLE"));
        assert!(!matches("VITE_*", "VIT"));
        assert!(!matches("VITE_*", "NEXT_TITLE"));
        assert_eq!(matches("api_url", "API_URL"), cfg!(windows));
        assert_eq!(matches("vite_*", "VITE_TITLE"), cfg!(windows));
    }
}
