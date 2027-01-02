use std::borrow::Cow;
use std::collections::BTreeMap;

use schemars::transform::transform_subschemas;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use toml::Spanned;

use crate::value::{Age, Concurrency, Routes, Size, Timeout};
use crate::{
    Affected, CacheMode, CheckInputs, CheckInputsWith, Continue, EnvMode, Hosting, Input, LogOrder,
    OutputLogs, ReleaseMode, Ui, VersionSource,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Located<T>(pub(crate) Spanned<T>);

impl<T> Located<T> {
    pub(crate) fn value(&self) -> &T {
        self.0.get_ref()
    }

    pub(crate) fn start(&self) -> usize {
        self.0.span().start
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Located<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Spanned::deserialize(deserializer).map(Self)
    }
}

impl<T: JsonSchema> JsonSchema for Located<T> {
    fn inline_schema() -> bool {
        T::inline_schema()
    }

    fn schema_name() -> Cow<'static, str> {
        T::schema_name()
    }

    fn schema_id() -> Cow<'static, str> {
        T::schema_id()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        T::json_schema(generator)
    }
}

pub(crate) type Strings = Option<Located<Vec<String>>>;
pub(crate) type Flag = Option<Located<bool>>;
pub(crate) type Globs = Option<Located<Vec<Located<String>>>>;
pub(crate) type Inputs = Option<Located<Vec<Located<Input>>>>;

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(
    title = "axle.toml",
    description = "Settings for Axle, the build tool for monorepos. See https://axlers.dev/docs/reference/configuration/."
)]
pub(crate) struct RootFile {
    #[serde(default)]
    #[schemars(
        description = "Presets this file builds on: package names, found in node_modules, or paths to TOML files. Later ones win."
    )]
    pub(crate) extends: Vec<Located<String>>,
    #[schemars(
        description = "Environment variables that change every task's hash. A name ending in * matches every variable it starts."
    )]
    pub(crate) global_env: Strings,
    #[schemars(
        description = "Environment variables every task sees without them changing its hash."
    )]
    pub(crate) global_pass_through_env: Strings,
    #[serde(rename = "env")]
    #[schemars(skip)]
    pub(crate) old_env: Strings,
    #[serde(rename = "passThroughEnv")]
    #[schemars(skip)]
    pub(crate) old_pass_through_env: Strings,
    #[schemars(
        description = "Whether variables that frameworks put into the build, such as NEXT_PUBLIC_*, change the hash. On by default."
    )]
    pub(crate) framework_env: Flag,
    #[schemars(
        description = "Globs of folders that are projects in any language, each with an axle.toml that has a name."
    )]
    pub(crate) projects: Strings,
    #[schemars(
        description = "Whether to find dependencies between packages and projects from the imports of their JavaScript and TypeScript files too, not only from package.json. Off by default."
    )]
    pub(crate) scan_imports: Flag,
    #[serde(default)]
    #[schemars(
        description = "Named sets of inputs that tasks refer to by name: globs, other sets, and commands whose output counts. default, every file of the project, can be redefined.",
        with = "BTreeMap<String, Vec<Input>>"
    )]
    pub(crate) inputs: BTreeMap<String, Located<Vec<Located<Input>>>>,
    #[schemars(
        description = "Globs of the files outside every project that count as inputs of every task. Without it, every such file does."
    )]
    pub(crate) global_inputs: Globs,
    #[schemars(
        description = "What --affected looks at: the inputs of each task, the default, or only which projects changed."
    )]
    pub(crate) affected: Option<Located<Affected>>,
    #[schemars(
        description = "The branch, tag or commit --affected compares with when neither --base nor AXLE_SCM_BASE names one, such as \"develop\". By default it's origin's default branch, then main or master."
    )]
    pub(crate) base: Option<Located<String>>,
    #[serde(default)]
    #[schemars(
        description = "Settings for each task by script name. Here they apply to that task in every project."
    )]
    pub(crate) tasks: BTreeMap<String, TaskFile>,
    #[serde(default)]
    #[schemars(description = "How axle run runs tasks.")]
    pub(crate) run: RunFile,
    #[serde(default)]
    #[schemars(
        description = "Where the local cache is, how big it may grow, and the remote cache."
    )]
    pub(crate) cache: CacheFile,
    #[serde(default)]
    #[schemars(description = "Commands run before and after every axle run.")]
    pub(crate) hooks: HooksFile,
    #[serde(default)]
    #[schemars(description = "What axle watch leaves out.")]
    pub(crate) watch: WatchFile,
    #[schemars(
        description = "What a build runs when a server builds this repository with axle runner. Read from the root axle.toml only, never from a preset."
    )]
    pub(crate) ci: Option<CiFile>,
    #[serde(default)]
    #[schemars(
        description = "A proxy that axle run and axle watch start while dev servers run, so they share one address."
    )]
    pub(crate) proxy: ProxyFile,
    #[serde(default)]
    #[schemars(description = "Files axle sync keeps in step with the graph.")]
    pub(crate) sync: SyncFile,
    #[serde(default)]
    #[schemars(
        description = "Which projects may depend on which, by tag, and the import checks of axle boundaries."
    )]
    pub(crate) boundaries: BoundariesFile,
    #[serde(default)]
    #[schemars(
        description = "How axle release works out versions, writes changelogs and publishes."
    )]
    pub(crate) release: ReleaseFile,
    #[schemars(
        description = "Plugins that teach Axle other kinds of projects and tasks, by name.",
        with = "Option<BTreeMap<String, PluginFile>>"
    )]
    pub(crate) plugins: Option<Located<BTreeMap<String, PluginFile>>>,
    #[schemars(
        description = "The repository's own generators for axle generate, by name: each a folder with generator.toml and its templates.",
        with = "Option<BTreeMap<String, GeneratorFile>>"
    )]
    pub(crate) generators: Option<Located<BTreeMap<String, GeneratorFile>>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GeneratorFile {
    #[schemars(description = "The generator's folder, relative to the repository root.")]
    pub(crate) path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PluginFile {
    #[schemars(
        description = "Where the plugin is: a folder in the repository relative to the root, npm:<package>@<version>, or the https:// address of a .tar.gz."
    )]
    pub(crate) source: String,
    #[schemars(
        description = "The SHA-256 of what Axle downloads for an npm or https:// source, as sha256-<hex>. axle add writes it."
    )]
    pub(crate) hash: Option<String>,
    #[schemars(
        description = "How many seconds the plugin may take to answer before Axle stops it. 30 by default."
    )]
    pub(crate) timeout: Option<u64>,
    #[serde(flatten)]
    #[schemars(description = "Every other key is the plugin's own setting and is passed to it.")]
    pub(crate) settings: serde_json::Map<String, Value>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ProjectFile {
    #[schemars(
        description = "The name of a project listed under projects at the root. A package's name comes from its package.json."
    )]
    pub(crate) name: Option<Located<String>>,
    #[schemars(description = "Labels for the project, which filters select with tag:<name>.")]
    pub(crate) tags: Strings,
    #[schemars(
        description = "Projects this one depends on that Axle can't see, by name. !name removes a dependency Axle found."
    )]
    pub(crate) implicit_dependencies: Strings,
    #[serde(default)]
    pub(crate) tasks: BTreeMap<String, TaskFile>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TaskFile {
    #[schemars(
        description = "What the task does, in a few words. axle list, axle show, the editors and AI agents show it. A variant keeps its task's."
    )]
    pub(crate) description: Option<Located<String>>,
    #[schemars(
        description = "What to run, through the system's shell. For a package it replaces the package.json script."
    )]
    pub(crate) command: Option<Located<String>>,
    #[schemars(
        description = "Arguments added after the command or script. With --affected and in axle watch, an argument {changedFiles} stands for the changed files the task reads, and {testFiles} for its test files the change reaches, as paths relative to its project."
    )]
    pub(crate) arguments: Strings,
    #[schemars(
        description = "The arguments used instead of arguments when Axle can't name the files for {changedFiles} or {testFiles}, so the task runs every test. Without it, arguments are used without those two."
    )]
    pub(crate) fallback_arguments: Strings,
    #[schemars(
        description = "The tasks this one waits for: ^build for build in every project it depends on, codegen for a task of the same project, api#dev for one project's task. Without it, a task waits for ^ itself."
    )]
    pub(crate) depends_on: Strings,
    #[schemars(
        description = "Globs of the files the task makes, relative to its project. ! leaves files out."
    )]
    pub(crate) outputs: Globs,
    #[schemars(
        description = "What the task reads, so that a change to it makes the task run again: globs relative to the project, {root}/ globs from the repository root, sets named in [inputs], ^set for that set in every project this one depends on, ^outputs for the outputs of the tasks it waits for, and { command = \"node --version\" } for the output of a command. ! leaves files out."
    )]
    pub(crate) inputs: Inputs,
    #[schemars(
        description = "Globs of the task's test files, relative to its project, for {testFiles}. ! leaves files out. By default, files named like *.test.ts or *.spec.ts and files in __tests__ folders."
    )]
    pub(crate) test_files: Globs,
    #[schemars(description = "Environment variables that change this task's hash.")]
    pub(crate) env: Strings,
    #[schemars(
        description = "Environment variables this task sees without them changing its hash."
    )]
    pub(crate) pass_through_env: Strings,
    #[serde(default)]
    #[schemars(description = "Variables set to a fixed value for this task.")]
    pub(crate) set_env: BTreeMap<String, Located<String>>,
    #[schemars(description = "false means the task always runs and is never stored.")]
    pub(crate) cache: Flag,
    #[schemars(
        description = "The task runs until stopped, such as a dev server. dev, start, serve, preview and watch are persistent unless this is false."
    )]
    pub(crate) persistent: Flag,
    #[schemars(description = "Tasks started alongside this persistent task and stopped with it.")]
    pub(crate) with: Strings,
    #[schemars(
        description = "When this persistent task counts as started, so that tasks waiting for it can begin."
    )]
    pub(crate) ready: Option<Located<ReadyFile>>,
    #[schemars(description = "The task never runs at the same time as another task.")]
    pub(crate) exclusive: Flag,
    #[schemars(
        description = "The task reads from the terminal: it gets standard input, runs alone and is never cached."
    )]
    pub(crate) interactive: Flag,
    #[schemars(
        description = "A plugin may run this task together with the same task of other projects in one process. Plugins set it on the tasks they add; false runs the task on its own."
    )]
    pub(crate) batch: Flag,
    #[schemars(
        description = "For a persistent task, axle watch restarts it when a file in its package changes. Off by default, since most dev servers reload on their own."
    )]
    pub(crate) restart: Flag,
    #[schemars(
        description = "How many more times to run the task when it fails, for tests that fail now and then. Axle warns about a task that passed only on a later try. 0 by default."
    )]
    pub(crate) retries: Option<Located<u8>>,
    #[schemars(
        description = "With axle run --shard, this task runs in every shard, each with its share of the test files for {testFiles}, so one large test suite is spread over CI machines. Needs {testFiles} in arguments."
    )]
    pub(crate) split: Flag,
    #[schemars(
        description = "How long the task may run before Axle stops it and fails it, such as \"90s\", \"10m\" or \"1h\". A task that runs until stopped has no limit."
    )]
    pub(crate) timeout: Option<Located<Timeout>>,
    #[serde(default)]
    #[schemars(
        description = "Named sets of these keys that apply over the task when axle run is given --variant with the name.",
        with = "BTreeMap<String, VariantSchema>"
    )]
    pub(crate) variants: BTreeMap<String, Located<Self>>,
}

pub(crate) struct VariantSchema;

impl JsonSchema for VariantSchema {
    fn schema_name() -> Cow<'static, str> {
        "Variant".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = TaskFile::json_schema(generator);
        if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
            properties.remove("variants");
            properties.remove("description");
        }
        schema
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ReadyFile {
    #[schemars(description = "Started once something listens on this port on this computer.")]
    pub(crate) port: Option<Located<u16>>,
    #[schemars(description = "Started once this http:// address answers without an error.")]
    pub(crate) url: Option<Located<String>>,
    #[schemars(description = "Started once the task prints a line containing this text.")]
    pub(crate) log: Option<Located<String>>,
    #[schemars(description = "How many seconds to wait before the task fails. 180 by default.")]
    pub(crate) timeout: Option<Located<u64>>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RunFile {
    #[schemars(description = "How many tasks run at once, such as 4 or \"50%\" of the cores.")]
    pub(crate) concurrency: Option<Located<Concurrency>>,
    #[schemars(description = "Whether to keep going after a task fails.")]
    pub(crate) r#continue: Option<Located<Continue>>,
    #[schemars(description = "Print lines as they come, or each task's together.")]
    pub(crate) log_order: Option<Located<LogOrder>>,
    #[schemars(description = "Which tasks' output to print.")]
    pub(crate) output_logs: Option<Located<OutputLogs>>,
    #[schemars(description = "Which environment variables tasks see.")]
    pub(crate) env_mode: Option<Located<EnvMode>>,
    #[schemars(
        description = "Whether to report tasks that use files that aren't among their inputs: warn, or error to fail the task. It slows tasks down."
    )]
    pub(crate) check_inputs: Option<Located<CheckInputs>>,
    #[schemars(
        description = "How to check inputs: tracing follows the files each task reads, on Linux only and the default there; sandbox runs each task again in a copy of the repository holding only its inputs, the default elsewhere."
    )]
    pub(crate) check_inputs_with: Option<Located<CheckInputsWith>>,
    #[schemars(
        description = "Show the run in an interactive view of every task, the default in a terminal, or as labelled lines with stream."
    )]
    pub(crate) ui: Option<Located<Ui>>,
    #[schemars(
        description = "Also write every task's output and the summary to this file, without colours. A relative path is relative to the repository root."
    )]
    pub(crate) log_file: Option<Located<String>>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CacheFile {
    #[schemars(
        description = "What the local and remote caches may do, such as \"local:rw,remote:r\", or \"none\"."
    )]
    pub(crate) mode: Option<Located<CacheMode>>,
    #[schemars(
        description = "The cache's folder. A relative path is relative to the repository root."
    )]
    pub(crate) dir: Option<Located<String>>,
    #[schemars(
        description = "Entries unused for this long are removed, such as \"14d\" or \"12h\"."
    )]
    pub(crate) max_age: Option<Located<Age>>,
    #[schemars(
        description = "Above this size the least recently used entries are removed, such as \"10GB\"."
    )]
    pub(crate) max_size: Option<Located<Size>>,
    #[serde(default)]
    #[schemars(description = "A cache shared with other machines, such as CI and the team's.")]
    pub(crate) remote: RemoteFile,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RemoteFile {
    #[schemars(
        description = "Where the remote cache is: the address of an axle-server, s3://bucket/prefix, azure://account/container/prefix, or a shared folder."
    )]
    pub(crate) url: Option<Located<String>>,
    #[schemars(
        description = "Keeps the entries of different teams or repositories apart on one server. Defaults to \"default\"."
    )]
    pub(crate) team: Option<Located<String>>,
    #[schemars(
        description = "Sign uploaded entries and refuse downloads without a matching signature, with the key in AXLE_REMOTE_CACHE_SIGNATURE_KEY."
    )]
    pub(crate) signature: Flag,
    #[schemars(
        description = "Encrypt entries before they leave the machine, with the key in AXLE_REMOTE_CACHE_ENCRYPTION_KEY."
    )]
    pub(crate) encryption: Flag,
    #[schemars(
        description = "Send a report of each run to the server, for a server that keeps the history of runs. Off by default."
    )]
    pub(crate) reports: Flag,
    #[schemars(
        description = "Send each task's output with the run's report, for a server that shows task logs. Output can hold secrets. Off by default."
    )]
    pub(crate) logs: Flag,
    #[schemars(
        description = "How long a request to the remote cache may go without progress before Axle gives up on it and carries on with the local cache, such as \"30s\" or \"2m\". \"30s\" by default."
    )]
    pub(crate) timeout: Option<Located<Timeout>>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ProxyFile {
    #[schemars(description = "The port the proxy listens on, on this machine, such as 3000.")]
    pub(crate) port: Option<Located<u16>>,
    #[schemars(
        description = "Where each request goes: a path such as /api, and the port of the dev server that answers it, such as 4000, or its address. The longest matching path wins."
    )]
    pub(crate) routes: Option<Located<Routes>>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CiFile {
    #[schemars(
        description = "A command every machine runs after checking the code out, such as the one that installs dependencies."
    )]
    pub(crate) setup: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "Commands every machine runs at the same time after checking the code out, before setup, such as installing two toolchains."
    )]
    pub(crate) prepare: Vec<String>,
    #[serde(default)]
    #[schemars(description = "Environment variables for every command and task of a build.")]
    pub(crate) env: BTreeMap<String, String>,
    #[schemars(
        description = "How long a build may print nothing before the command that hangs is stopped and the build fails, such as \"10m\". No limit by default."
    )]
    pub(crate) silence: Option<Timeout>,
    #[schemars(
        description = "How large each hosted machine is: small, medium, large or xlarge. The server's usual size by default."
    )]
    pub(crate) size: Option<String>,
    #[schemars(
        description = "The name of the image hosted machines start from, one of those the server offers. The server's usual image by default."
    )]
    pub(crate) image: Option<String>,
    #[schemars(
        description = "The tasks a build runs, as axle run takes them, spread over the machines."
    )]
    pub(crate) tasks: Vec<String>,
    #[serde(default)]
    #[schemars(
        description = "Commands the first machine runs in order once the tasks pass. One that fails, fails the build."
    )]
    pub(crate) after: Vec<String>,
    #[schemars(description = "How many machines a build uses, from 1 to 16. 1 by default.")]
    pub(crate) machines: Option<u32>,
    #[serde(default)]
    #[schemars(
        description = "The branches whose pushes start a build. One * in a name stands for any text, as in release/*. Without it, every branch does."
    )]
    pub(crate) branches: Vec<String>,
    #[schemars(description = "Whether pull requests start a build. On by default.")]
    pub(crate) pull_requests: Option<bool>,
    #[serde(default)]
    #[schemars(
        description = "More machines of another kind, by name: how many, their size and image, and the tasks they take."
    )]
    pub(crate) pools: BTreeMap<String, CiPoolFile>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CiPoolFile {
    #[schemars(description = "How many machines the pool adds to a build. 1 by default.")]
    pub(crate) machines: Option<u32>,
    #[schemars(
        description = "How large the pool's hosted machines are: small, medium, large or xlarge. The size of [ci] by default."
    )]
    pub(crate) size: Option<String>,
    #[schemars(
        description = "The name of the image the pool's hosted machines start from. The image of [ci] by default."
    )]
    pub(crate) image: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "The tasks the pool's machines take, by name, such as build. Without it, they take any task."
    )]
    pub(crate) tasks: Vec<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct WatchFile {
    #[schemars(
        description = "Globs of files that never start a run of axle watch, besides those Git ignores."
    )]
    pub(crate) ignore: Strings,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ReleaseFile {
    #[schemars(
        description = "independent gives each package its own version; fixed gives every package the same one. Independent by default."
    )]
    pub(crate) mode: Option<Located<ReleaseMode>>,
    #[schemars(
        description = "Where versions come from: commits, from Conventional Commits, or changes, from the change files in .changes. Commits by default."
    )]
    pub(crate) versions: Option<Located<VersionSource>>,
    #[schemars(
        description = "Whether axle release writes each released package's CHANGELOG.md, or the root's in fixed mode. On by default."
    )]
    pub(crate) changelog: Flag,
    #[schemars(
        description = "github or gitlab: where axle release publish creates a release for each tag. Leave out for none."
    )]
    pub(crate) hosting: Option<Located<Hosting>>,
    #[schemars(
        description = "More files whose version follows a fixed release, such as Cargo.toml: on each line that mentions version, the old version becomes the new one."
    )]
    pub(crate) also_update: Strings,
    #[schemars(
        description = "The format of each tag, with {name} for the package's name, or the group's in a fixed group, and {version}. {name}@{version} by default, and v{version} for a fixed repository."
    )]
    pub(crate) tag: Option<Located<String>>,
    #[schemars(
        description = "Named sets of packages released together, each with its own settings. Packages outside every group follow the settings above.",
        with = "Option<Vec<ReleaseGroupFile>>"
    )]
    pub(crate) groups: Option<Located<Vec<ReleaseGroupFile>>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ReleaseGroupFile {
    #[schemars(description = "The group's name, for axle release --group and its tags.")]
    pub(crate) name: String,
    #[schemars(
        description = "The packages in the group, by name or by a glob such as @acme/sdk-*. A package can be in only one group."
    )]
    pub(crate) packages: Vec<String>,
    #[schemars(
        description = "independent or fixed, for the packages in the group. The same as [release] mode when left out."
    )]
    pub(crate) mode: Option<ReleaseMode>,
    #[schemars(
        description = "commits or changes, for the packages in the group. The same as [release] versions when left out."
    )]
    pub(crate) versions: Option<VersionSource>,
    #[schemars(
        description = "The format of the group's tags, with {name} and {version}. {name}@{version} by default, where {name} is the group's name in a fixed group."
    )]
    pub(crate) tag: Option<String>,
    #[schemars(
        description = "Whether the group's packages get changelogs. The same as [release] changelog when left out."
    )]
    pub(crate) changelog: Option<bool>,
    #[schemars(
        description = "More files whose version follows the group's, such as a plugin's gradle.properties, in a fixed group: on each line that mentions version, the old version becomes the new one."
    )]
    #[serde(default)]
    pub(crate) also_update: Vec<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct BoundariesFile {
    #[schemars(
        description = "Rules checked by axle boundaries, each about the projects with one tag. A project matched by several rules must keep each.",
        with = "Option<Vec<RuleFile>>"
    )]
    pub(crate) rules: Option<Located<Vec<RuleFile>>>,
    #[schemars(
        description = "Whether axle boundaries checks that each file imports only packages its package.json declares, and no other package's files. On by default."
    )]
    pub(crate) undeclared_imports: Flag,
    #[schemars(
        description = "Import specifiers axle boundaries leaves alone, such as path aliases. * matches any characters."
    )]
    pub(crate) ignore_imports: Strings,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RuleFile {
    #[schemars(description = "The tag of the projects the rule is about, or * for every project.")]
    pub(crate) tag: String,
    #[schemars(
        description = "Tags a dependency of these projects must have one of. Leave out to allow any."
    )]
    pub(crate) allow: Option<Vec<String>>,
    #[schemars(description = "Tags no dependency of these projects may have.")]
    #[serde(default)]
    pub(crate) deny: Vec<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SyncFile {
    #[schemars(
        description = "Whether axle sync sets the references of each package's tsconfig.json to the packages it depends on. Off by default."
    )]
    pub(crate) typescript_references: Flag,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct HooksFile {
    #[schemars(
        description = "Commands run at the root, in order, before any task. If one fails, nothing runs."
    )]
    pub(crate) before: Strings,
    #[schemars(
        description = "Commands run when the run ends, with AXLE_RUN_STATUS set to passed, failed or stopped."
    )]
    pub(crate) after: Strings,
}

fn generated<T: JsonSchema>() -> Value {
    schemars::generate::SchemaSettings::draft07()
        .with_transform(without_null)
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
}

pub(crate) fn file_schema(project: bool) -> Value {
    sorted(if project {
        generated::<ProjectFile>()
    } else {
        generated::<RootFile>()
    })
}

pub(crate) fn schema() -> Value {
    let mut schema = generated::<RootFile>();
    let project = generated::<ProjectFile>();
    if let (Some(Value::Object(into)), Some(Value::Object(from))) =
        (schema.get_mut("properties"), project.get("properties"))
    {
        for (key, value) in from {
            into.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
    sorted(schema)
}

fn sorted(value: Value) -> Value {
    match value {
        Value::Object(fields) => {
            let mut fields: Vec<(String, Value)> = fields.into_iter().collect();
            fields.sort_by(|(left, _), (right, _)| left.cmp(right));
            Value::Object(
                fields
                    .into_iter()
                    .map(|(key, value)| (key, sorted(value)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

fn without_null(schema: &mut Schema) {
    transform_subschemas(&mut without_null, schema);
    let null = |value: &Value| value.get("type") == Some(&Value::from("null"));
    if let Some(Value::Array(types)) = schema.get_mut("type") {
        types.retain(|kind| kind != "null");
        if let [only] = types.as_slice() {
            let only = only.clone();
            schema.insert("type".to_owned(), only);
        }
    }
    if let Some(Value::Array(choices)) = schema.get("anyOf")
        && choices.iter().any(null)
    {
        let kept: Vec<Value> = choices
            .iter()
            .filter(|choice| !null(choice))
            .cloned()
            .collect();
        schema.remove("anyOf");
        match kept.as_slice() {
            [Value::Object(only)] => {
                for (key, value) in only {
                    schema.insert(key.clone(), value.clone());
                }
            }
            _ => {
                schema.insert("anyOf".to_owned(), Value::Array(kept));
            }
        }
    }
}
