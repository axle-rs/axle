mod error;
mod file;
mod inputs;
mod merge;
mod projects;
mod value;

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize, Serializer};

pub use axle_boundaries::Rule;
pub use error::Error;
pub use inputs::{Expanded, Pattern, Scope};
pub use value::{Access, Age, CacheMode, Concurrency, Input, Routes, Size, Timeout, Upstream};

use file::{ProjectFile, RootFile};
use merge::Layer;

pub const FILE: &str = "axle.toml";
pub(crate) const READY_TIMEOUT: u64 = 180;
pub const FROM_ROOT: &str = "{root}/";
pub const CHANGED_FILES: &str = "{changedFiles}";
pub const TEST_FILES: &str = "{testFiles}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Root,
    Package,
    Project,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Default,
    Script,
    File { path: String, line: usize },
    Variable(&'static str),
    Flag(&'static str),
    Plugin(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sourced<T> {
    pub value: T,
    pub from: Source,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub adds_to: Vec<Source>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Check {
    Port(u16),
    Url(String),
    Log(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ready {
    pub check: Sourced<Check>,
    pub timeout: Sourced<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<Sourced<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<Sourced<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arguments: Option<Sourced<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback_arguments: Option<Sourced<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depends_on: Option<Sourced<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outputs: Option<Sourced<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inputs: Option<Sourced<Vec<Input>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test_files: Option<Sourced<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env: Option<Sourced<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pass_through_env: Option<Sourced<Vec<String>>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub set_env: BTreeMap<String, Sourced<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache: Option<Sourced<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persistent: Option<Sourced<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub with: Option<Sourced<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ready: Option<Ready>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclusive: Option<Sourced<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interactive: Option<Sourced<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<Sourced<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restart: Option<Sourced<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retries: Option<Sourced<u8>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split: Option<Sourced<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<Sourced<Timeout>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: BTreeMap<String, Source>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
pub enum Continue {
    Never,
    Always,
    DependenciesSuccessful,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
pub enum LogOrder {
    Stream,
    Grouped,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
pub enum OutputLogs {
    Full,
    NewOnly,
    HashOnly,
    ErrorsOnly,
    None,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReleaseMode {
    #[default]
    Independent,
    Fixed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum VersionSource {
    #[default]
    Commits,
    Changes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Hosting {
    Github,
    Gitlab,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub mode: ReleaseMode,
    pub versions: VersionSource,
    pub changelog: bool,
    pub hosting: Option<Hosting>,
    pub also_update: Vec<String>,
    pub tag: Option<String>,
    pub groups: Vec<ReleaseGroup>,
}

impl Default for Release {
    fn default() -> Self {
        Self {
            mode: ReleaseMode::default(),
            versions: VersionSource::default(),
            changelog: true,
            hosting: None,
            also_update: Vec::new(),
            tag: None,
            groups: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseGroup {
    pub name: String,
    pub packages: Vec<String>,
    pub mode: Option<ReleaseMode>,
    pub versions: Option<VersionSource>,
    pub tag: Option<String>,
    pub changelog: Option<bool>,
    pub also_update: Vec<String>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
pub enum EnvMode {
    Strict,
    Loose,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
pub enum CheckInputs {
    Off,
    Warn,
    Error,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
pub enum CheckInputsWith {
    Tracing,
    Sandbox,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
pub enum Ui {
    Stream,
    Tui,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Affected {
    Tasks,
    Projects,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Run {
    pub concurrency: Option<Sourced<Concurrency>>,
    pub r#continue: Option<Sourced<Continue>>,
    pub log_order: Option<Sourced<LogOrder>>,
    pub output_logs: Option<Sourced<OutputLogs>>,
    pub env_mode: Option<Sourced<EnvMode>>,
    pub check_inputs: Option<Sourced<CheckInputs>>,
    pub check_inputs_with: Option<Sourced<CheckInputsWith>>,
    pub ui: Option<Sourced<Ui>>,
    pub log_file: Option<Sourced<PathBuf>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cache {
    pub mode: Option<Sourced<CacheMode>>,
    pub dir: Option<Sourced<PathBuf>>,
    pub max_age: Option<Sourced<Age>>,
    pub max_size: Option<Sourced<Size>>,
    pub remote: Remote,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Remote {
    pub url: Option<Sourced<String>>,
    pub team: Option<Sourced<String>>,
    pub signature: Option<Sourced<bool>>,
    pub encryption: Option<Sourced<bool>>,
    pub reports: Option<Sourced<bool>>,
    pub logs: Option<Sourced<bool>>,
    pub timeout: Option<Sourced<Timeout>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Boundaries {
    pub rules: Vec<Rule>,
    pub undeclared_imports: bool,
    pub ignore_imports: Vec<String>,
}

impl Default for Boundaries {
    fn default() -> Self {
        Self {
            rules: Vec::new(),
            undeclared_imports: true,
            ignore_imports: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sync {
    pub typescript_references: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Proxy {
    pub port: Option<Sourced<u16>>,
    pub routes: Vec<(String, Upstream)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Watch {
    pub ignore: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ci {
    pub setup: Option<String>,
    pub prepare: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub silence: Option<Duration>,
    pub size: Option<String>,
    pub image: Option<String>,
    pub tasks: Vec<String>,
    pub after: Vec<String>,
    pub machines: u32,
    pub branches: Vec<String>,
    pub pull_requests: bool,
    pub pools: Vec<Pool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pool {
    pub name: String,
    pub machines: u32,
    pub size: Option<String>,
    pub image: Option<String>,
    pub tasks: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hooks {
    pub before: Vec<String>,
    pub after: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub name: String,
    pub folder: String,
    pub tasks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratorEntry {
    pub name: String,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginEntry {
    pub name: String,
    pub source: String,
    pub hash: Option<String>,
    pub timeout: Option<u64>,
    pub settings: serde_json::Map<String, serde_json::Value>,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contributed {
    pub plugin: String,
    pub project: String,
    pub folder: String,
    pub name: String,
    pub command: String,
    pub settings: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    UnmatchedProjects {
        pattern: String,
    },
    UnreadableFolder {
        folder: String,
        reason: String,
    },
    PluginSkipped {
        plugin: String,
        problem: String,
        hint: String,
    },
    SharedTask {
        task: String,
        project: String,
        plugins: [String; 2],
        hint: String,
    },
    UnknownSetting {
        plugin: String,
        setting: String,
        hint: String,
    },
}

#[derive(Debug)]
pub struct Root(Vec<Layer<RootFile>>);

#[derive(Debug)]
pub struct Config {
    pub global_env: Vec<String>,
    pub global_pass_through_env: Vec<String>,
    pub framework_env: bool,
    pub inputs: BTreeMap<String, Sourced<Vec<Input>>>,
    pub global_inputs: Option<Sourced<Vec<String>>>,
    pub affected: Option<Sourced<Affected>>,
    pub base: Option<Sourced<String>>,
    pub projects: Vec<Project>,
    pub plugins: Vec<PluginEntry>,
    pub generators: Vec<GeneratorEntry>,
    pub sync: Sync,
    pub boundaries: Boundaries,
    pub release: Release,
    pub scan_imports: bool,
    pub run: Run,
    pub cache: Cache,
    pub hooks: Hooks,
    pub watch: Watch,
    pub proxy: Proxy,
    pub warnings: Vec<Warning>,
    root: Vec<Layer<RootFile>>,
    files: HashMap<String, Layer<ProjectFile>>,
    plugged: HashMap<String, Vec<Layer<ProjectFile>>>,
}

impl Default for Config {
    fn default() -> Self {
        merge::settings(Path::new(""), Vec::new(), HashMap::new())
    }
}

impl<T> Sourced<T> {
    #[must_use]
    pub const fn new(value: T, from: Source) -> Self {
        Self {
            value,
            from,
            adds_to: Vec::new(),
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Default => f.write_str("default"),
            Self::Script => f.write_str("package.json"),
            Self::File { path, line } => write!(f, "{path}:{line}"),
            Self::Variable(name) | Self::Flag(name) => f.write_str(name),
            Self::Plugin(name) => write!(f, "plugin {name}"),
        }
    }
}

impl Serialize for Source {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Port(port) => write!(f, "port {port}"),
            Self::Url(url) => f.write_str(url),
            Self::Log(text) => write!(f, "a line containing \"{text}\""),
        }
    }
}

trait Field<T> {
    fn value(&self) -> Option<&T>;
}

impl<T> Field<T> for Option<Sourced<T>> {
    fn value(&self) -> Option<&T> {
        self.as_ref().map(|found| &found.value)
    }
}

impl Task {
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.value().map(String::as_str)
    }

    #[must_use]
    pub fn arguments(&self) -> &[String] {
        self.arguments.value().map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn fallback_arguments(&self) -> Option<&[String]> {
        self.fallback_arguments.value().map(Vec::as_slice)
    }

    #[must_use]
    pub fn names_files(&self) -> bool {
        self.arguments()
            .iter()
            .any(|argument| argument == CHANGED_FILES || argument == TEST_FILES)
    }

    #[must_use]
    pub fn test_files(&self) -> Option<&[String]> {
        self.test_files.value().map(Vec::as_slice)
    }

    #[must_use]
    pub fn depends_on(&self) -> Option<&[String]> {
        self.depends_on.value().map(Vec::as_slice)
    }

    #[must_use]
    pub fn outputs(&self) -> Option<&[String]> {
        self.outputs.value().map(Vec::as_slice)
    }

    #[must_use]
    pub fn outputs_from_root(&self, folder: &str) -> Option<Vec<String>> {
        let folder = axle_paths::prefix(folder);
        Some(
            self.outputs()?
                .iter()
                .map(|glob| {
                    let (bang, rest) = glob
                        .strip_prefix('!')
                        .map_or(("", glob.as_str()), |rest| ("!", rest));
                    match rest.strip_prefix(FROM_ROOT) {
                        Some(path) => format!("{bang}{path}"),
                        None if folder.is_empty() => format!("{bang}{rest}"),
                        None => format!("{bang}{folder}/{rest}"),
                    }
                })
                .collect(),
        )
    }

    #[must_use]
    pub fn inputs(&self) -> Option<&[Input]> {
        self.inputs.value().map(Vec::as_slice)
    }

    #[must_use]
    pub fn env(&self) -> &[String] {
        self.env.value().map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn pass_through_env(&self) -> &[String] {
        self.pass_through_env.value().map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn with(&self) -> &[String] {
        self.with.value().map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn persistent(&self) -> Option<bool> {
        self.persistent.value().copied()
    }

    #[must_use]
    pub fn exclusive(&self) -> bool {
        self.exclusive.value() == Some(&true)
    }

    #[must_use]
    pub fn interactive(&self) -> bool {
        self.interactive.value() == Some(&true)
    }

    #[must_use]
    pub fn restarts(&self) -> bool {
        self.restart.value() == Some(&true)
    }

    #[must_use]
    pub fn retries(&self) -> u8 {
        self.retries.value().copied().unwrap_or(0)
    }

    #[must_use]
    pub fn split(&self) -> bool {
        self.split.value() == Some(&true) && self.names_files()
    }

    #[must_use]
    pub fn timeout(&self) -> Option<Duration> {
        self.timeout.value().map(|timeout| timeout.0)
    }

    #[must_use]
    pub fn batched_by(&self) -> Option<&str> {
        if self.batch.value() != Some(&true)
            || self.exclusive()
            || self.interactive()
            || self.retries() > 0
            || self.timeout.is_some()
        {
            return None;
        }
        match self.command.as_ref().map(|found| &found.from) {
            Some(Source::Plugin(plugin)) => Some(plugin),
            _ => None,
        }
    }

    #[must_use]
    pub fn cache(&self) -> bool {
        !self.interactive() && self.cache.value() != Some(&false)
    }
}

impl Config {
    #[must_use]
    pub fn declares(&self, script: &str) -> bool {
        self.root
            .iter()
            .any(|layer| layer.file.tasks.contains_key(script))
    }

    #[must_use]
    pub fn task(&self, folder: &str, script: &str, variant: Option<&str>) -> Task {
        merge::task(
            self.plugged.get(folder).map_or(&[], Vec::as_slice),
            &self.root,
            self.files.get(folder),
            script,
            variant,
        )
    }

    #[must_use]
    pub fn commands(&self, folder: &str) -> Vec<&str> {
        let own = match self.files.get(folder) {
            Some(project) => Some(&project.file.tasks),
            None if folder == "." => self.root.last().map(|root| &root.file.tasks),
            None => None,
        };
        let mut names: Vec<&str> = Vec::new();
        for tasks in self
            .plugged
            .get(folder)
            .into_iter()
            .flatten()
            .map(|layer| &layer.file.tasks)
            .chain(own)
        {
            for (name, task) in tasks {
                if task.command.is_some() && !names.contains(&name.as_str()) {
                    names.push(name);
                }
            }
        }
        names
    }

    pub fn add_tasks(&mut self, tasks: Vec<Contributed>) -> Result<(), Error> {
        let mut givers: BTreeMap<(String, String), String> = BTreeMap::new();
        for task in tasks {
            let key = (task.folder.clone(), task.name.clone());
            match givers.get(&key) {
                Some(first) if *first != task.plugin => self.warnings.push(Warning::SharedTask {
                    task: task.name.clone(),
                    project: task.project.clone(),
                    plugins: [first.clone(), task.plugin.clone()],
                    hint: format!(
                        "Give the task another name in one plugin's table in axle.toml, such as {name} = \"{name}:{plugin}\" under [plugins.{plugin}], or leave it out with false.",
                        name = task.name,
                        plugin = task.plugin
                    ),
                }),
                Some(_) => {}
                None => {
                    givers.insert(key, task.plugin.clone());
                }
            }
            let folder = task.folder.clone();
            let layer = merge::contributed(task, &self.root)?;
            self.plugged.entry(folder).or_default().push(layer);
        }
        Ok(())
    }

    #[must_use]
    pub fn tags(&self, folder: &str) -> Option<Sourced<Vec<String>>> {
        self.files.get(folder)?.strings(|file| &file.tags)
    }

    #[must_use]
    pub fn implicit_dependencies(&self, folder: &str) -> Option<Sourced<Vec<String>>> {
        self.files
            .get(folder)?
            .strings(|file| &file.implicit_dependencies)
    }
}

pub fn read_root(root: &Path) -> Result<Root, Error> {
    merge::read_root(root).map(Root)
}

pub fn read_ci(root: &Path) -> Result<Option<Ci>, Error> {
    merge::read_ci(root)
}

impl Root {
    #[must_use]
    pub fn plugins(&self) -> Vec<PluginEntry> {
        merge::plugins(&self.0)
    }

    #[must_use]
    pub fn files(&self) -> Vec<&str> {
        self.0.iter().map(|layer| layer.path.as_str()).collect()
    }
}

pub fn read_projects(root: &Path, settings: Root, folders: &[&str]) -> Result<Config, Error> {
    merge::read_projects(root, settings.0, folders)
}

pub fn check_text(root: &Path, shown: &str, text: &str, kind: FileKind) -> Result<(), Error> {
    merge::check_text(root, shown, text, kind)
}

#[must_use]
pub fn preset(root: &Path, file: &Path, name: &str) -> Option<PathBuf> {
    merge::preset(root, file, name)
}

#[must_use]
pub fn file_schema(kind: FileKind) -> serde_json::Value {
    file::file_schema(kind != FileKind::Root)
}

#[must_use]
pub fn schema() -> serde_json::Value {
    file::schema()
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnmatchedProjects { pattern } => write!(
                f,
                "the pattern \"{pattern}\" under projects in {FILE} doesn't match any folder with an {FILE}, so it adds no projects"
            ),
            Self::UnreadableFolder { folder, reason } => write!(
                f,
                "Axle couldn't look inside {folder}, so projects in it are missing: {reason}"
            ),
            Self::PluginSkipped {
                plugin, problem, ..
            } => write!(
                f,
                "Axle carried on without the plugin {plugin}, so its projects and tasks are missing: {problem}"
            ),
            Self::SharedTask {
                task,
                project,
                plugins: [first, second],
                ..
            } => write!(
                f,
                "the plugins {first} and {second} both give {project} a {task} task, so it runs {second}'s command"
            ),
            Self::UnknownSetting {
                plugin, setting, ..
            } => write!(
                f,
                "the plugin {plugin} has no setting named {setting}, so it's ignored"
            ),
        }
    }
}

impl Warning {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnmatchedProjects { .. } => "project-pattern-matches-nothing",
            Self::UnreadableFolder { .. } => "folder-could-not-be-read",
            Self::PluginSkipped { .. } => "plugin-skipped",
            Self::SharedTask { .. } => "task-from-two-plugins",
            Self::UnknownSetting { .. } => "unknown-plugin-setting",
        }
    }

    #[must_use]
    pub fn hint(&self) -> &str {
        match self {
            Self::UnmatchedProjects { .. } => {
                "Fix or remove the pattern, or add an axle.toml with a name to the folder."
            }
            Self::UnreadableFolder { .. } => {
                "Fix the folder's permissions, or narrow the patterns under projects so they don't reach it."
            }
            Self::PluginSkipped { hint, .. }
            | Self::UnknownSetting { hint, .. }
            | Self::SharedTask { hint, .. } => hint,
        }
    }
}
