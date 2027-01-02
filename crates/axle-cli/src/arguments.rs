use std::env;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;

use axle_config::{
    Age, CacheMode, CheckInputs, CheckInputsWith, Concurrency, Continue, EnvMode, LogOrder,
    OutputLogs, Ui,
};
use axle_engine::Failed;
use axle_repository::closest;
use axle_task_graph::Shard;
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};

use crate::{output, run};

pub(crate) const CONCURRENCY_VALUES: &str = "a number such as 4, or a share such as 50%";
pub(crate) const CACHE_VALUES: &str =
    "local: and remote: with rw, r, w or off, such as local:rw,remote:r, or none";
pub(crate) const AGE_VALUES: &str = "a number of days or hours, such as 7d or 12h";

#[derive(Parser)]
#[command(
    name = "axle",
    bin_name = "axle",
    about = "Axle, the build tool for monorepos",
    disable_version_flag = true,
    disable_help_subcommand = true,
    subcommand_precedence_over_arg = true
)]
pub(crate) struct Arguments {
    #[arg(short = 'V', long, help = "Show which version of Axle is installed")]
    pub(crate) version: bool,
    #[command(subcommand)]
    pub(crate) command: Option<Command>,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    #[command(about = "Show every package, its scripts and the packages it depends on")]
    List(ListOptions),
    #[command(about = "Run scripts in every package that has them, dependencies first")]
    Run(RunOptions),
    #[command(about = "Run any command in each package's folder, dependencies first")]
    Exec(ExecOptions),
    #[command(about = "Run tasks, then run them again whenever the files they read change")]
    Watch(WatchOptions),
    #[command(about = "Show how packages depend on each other, or the order tasks would run in")]
    Graph(GraphOptions),
    #[command(about = "Show which packages a change affects, and why")]
    Affected {
        #[arg(long, help = "Print the list as JSON, for other tools to read")]
        json: bool,
        #[arg(
            long,
            value_name = "PACKAGE",
            num_args = 0..,
            help = "Exit with 1 when any package, or any of the packages named, is affected, and 0 when none is"
        )]
        exit_code: Option<Vec<String>>,
        #[arg(
            long,
            conflicts_with = "exit_code",
            help = "List the test files the change reaches in each affected package, rather than the packages"
        )]
        files: bool,
        #[arg(
            long,
            value_name = "TASK",
            default_value = "test",
            requires = "files",
            help = "The task whose test files --files lists"
        )]
        task: String,
        #[command(flatten)]
        compare: Compare,
    },
    #[command(about = "Show a package's settings and where each one came from")]
    Show {
        #[arg(value_name = "PACKAGE", help = "The name of a package")]
        package: String,
        #[arg(long, help = "Print the settings as JSON, for other tools to read")]
        json: bool,
    },
    #[command(about = "Explain an answer, such as why a package is affected")]
    Why {
        #[command(subcommand)]
        question: Option<Why>,
    },
    #[command(about = "Show or clean the local cache, or clean the remote one")]
    Cache {
        #[command(subcommand)]
        action: Option<CacheAction>,
    },
    #[command(about = "Add Axle to this repository")]
    Init {
        #[arg(long, help = "Replace an axle.toml that is already there")]
        force: bool,
        #[arg(long, help = "Show the changes as a diff, and write nothing")]
        dry_run: bool,
    },
    #[command(about = "Create a new monorepo from a template, asking what it should hold")]
    Create(CreateOptions),
    #[command(about = "Create a package or files from a generator, or list the generators")]
    Generate(GenerateOptions),
    #[command(about = "Check which projects depend on which, and what each file imports")]
    Boundaries(BoundariesOptions),
    #[command(about = "Give changed packages new versions, changelogs and tags, or publish them")]
    Release(ReleaseOptions),
    #[command(
        about = "Write a smaller copy of the repository with only the packages given and what they need, for Docker"
    )]
    Prune {
        #[arg(
            value_name = "PACKAGE",
            required = true,
            help = "The packages to keep, with the workspace packages they depend on"
        )]
        packages: Vec<String>,
        #[arg(
            long,
            value_name = "FOLDER",
            default_value = "out",
            help = "The new or empty folder to write the copy into"
        )]
        out: PathBuf,
        #[arg(
            long,
            help = "Write the files needed to install into json and every file into full, for Docker's layer cache"
        )]
        docker: bool,
        #[arg(
            long,
            help = "Leave out devDependencies, and the lockfile entries only they need"
        )]
        production: bool,
    },
    #[command(about = "Bring another Git repository into a folder, keeping its history")]
    Import {
        #[arg(value_name = "REPOSITORY", help = "The repository's address or folder")]
        repository: String,
        #[arg(
            value_name = "FOLDER",
            help = "The new folder to put it in, relative to the repository root"
        )]
        folder: String,
        #[arg(
            long,
            value_name = "BRANCH",
            help = "The branch to import, instead of the repository's default"
        )]
        branch: Option<String>,
    },
    #[command(about = "Update axle.toml and plugins' settings for this version of Axle")]
    Migrate {
        #[arg(long, help = "Change nothing, and fail if anything needs migrating")]
        check: bool,
        #[arg(long, help = "Show the changes as a diff, and write nothing")]
        dry_run: bool,
        #[arg(
            long,
            help = "Also update the tools the plugins know about, and the code that their new versions need changed"
        )]
        upgrade: bool,
    },
    #[command(
        about = "Update files that follow from the graph, such as TypeScript project references"
    )]
    Sync {
        #[arg(long, help = "Change nothing, and fail if any file is out of date")]
        check: bool,
        #[arg(long, help = "Show the changes as a diff, and write nothing")]
        dry_run: bool,
    },
    #[command(about = "Start the language server for axle.toml, for editors")]
    Lsp,
    #[command(about = "Keep the repository loaded and answer questions about it, for editors")]
    Daemon,
    #[command(about = "Start the MCP server, for AI coding agents")]
    Mcp,
    #[command(about = "Set up other tools to use Axle")]
    Setup {
        #[command(subcommand)]
        what: Option<Setup>,
    },
    #[command(about = "Add plugins to axle.toml, downloading each and recording its hash")]
    Add {
        #[arg(
            value_name = "PLUGIN",
            required = true,
            help = "Each plugin to add: the name of an official or community plugin, a folder, npm:<package>[@<version>] or the https:// address of a .tar.gz"
        )]
        plugins: Vec<String>,
        #[arg(
            long,
            help = "The name to list the plugin under, instead of the one it gives itself; only with one plugin"
        )]
        name: Option<String>,
    },
    #[command(about = "Save a token for a remote cache server, after checking it")]
    Login {
        #[arg(
            value_name = "URL",
            help = "The server's address; defaults to url under [cache.remote] in axle.toml"
        )]
        url: Option<String>,
        #[arg(
            long,
            help = "The team to check the token against; defaults to the repository's team, or \"default\""
        )]
        team: Option<String>,
    },
    #[command(about = "Forget the token saved for a remote cache server")]
    Logout {
        #[arg(
            value_name = "URL",
            help = "The server's address; defaults to url under [cache.remote] in axle.toml"
        )]
        url: Option<String>,
    },
    #[command(about = "Connect this repository to a remote cache in axle.toml")]
    Link {
        #[arg(
            value_name = "URL",
            help = "The address of an axle-server, s3://bucket/prefix, azure://account/container/prefix or a shared folder"
        )]
        url: String,
        #[arg(
            long,
            help = "Keep this repository's entries apart under this team's name"
        )]
        team: Option<String>,
        #[arg(
            long,
            help = "Send a report of each run to the server, which must keep the history of runs"
        )]
        reports: bool,
    },
    #[command(about = "Disconnect this repository from its remote cache in axle.toml")]
    Unlink,
    #[command(
        about = "Run the tasks of a build that axle run --distributed started in another CI job"
    )]
    Agent(AgentOptions),
    #[command(
        about = "Take jobs from a server that runs pipelines: check the code out, set it up and run the build"
    )]
    Runner(RunnerOptions),
    #[command(about = "List the official and community plugins, and the ones this repository uses")]
    Plugins {
        #[arg(long, help = "Print the list as JSON, for other tools to read")]
        json: bool,
    },
    #[command(about = "Find the pages of Axle's documentation about something")]
    Docs {
        #[arg(
            value_name = "SEARCH",
            help = "The words to look for, such as remote cache; without them, where the documentation is"
        )]
        search: Vec<String>,
        #[arg(long, help = "Print the pages as JSON, for other tools to read")]
        json: bool,
    },
    #[command(
        about = "Show Axle's version, the system, the repository's setup and the tools it uses, for bug reports"
    )]
    Info {
        #[arg(long, help = "Print it as JSON, for other tools to read")]
        json: bool,
    },
    #[command(about = "Print the script that completes axle's commands and options in a shell")]
    Completion {
        #[arg(value_name = "SHELL", help = "The shell to complete in")]
        shell: clap_complete::Shell,
    },
}

#[derive(Args)]
pub(crate) struct GenerateOptions {
    #[arg(
        value_name = "GENERATOR",
        help = "The generator to run; leave it out to pick one in a terminal, or to list them"
    )]
    pub(crate) generator: Option<String>,
    #[arg(
        value_name = "NAME",
        help = "The value of the generator's name variable, such as the new package's name"
    )]
    pub(crate) name: Option<String>,
    #[arg(
        long = "set",
        value_name = "VARIABLE=VALUE",
        help = "Give a variable's value; repeat it for each variable"
    )]
    pub(crate) set: Vec<String>,
    #[arg(
        long,
        value_name = "FOLDER",
        help = "Write the files into this folder, relative to the repository's root, instead of the generator's own"
    )]
    pub(crate) folder: Option<String>,
    #[arg(
        long = "with",
        value_name = "FRAMEWORK",
        conflicts_with = "copy",
        help = "For generators app and package: start it with a framework's own tool, an Axle template or a plugin generator, such as next, library or react:app"
    )]
    pub(crate) framework: Option<String>,
    #[arg(
        long,
        value_name = "SOURCE",
        help = "For generators app and package: copy this package, folder or GitHub address"
    )]
    pub(crate) copy: Option<String>,
    #[arg(long, help = "Show the files as a diff, and write nothing")]
    pub(crate) dry_run: bool,
    #[arg(
        long,
        conflicts_with = "dry_run",
        help = "Add the generator's plugin to axle.toml first if it isn't there yet, without asking"
    )]
    pub(crate) add: bool,
    #[arg(
        long,
        conflicts_with = "dry_run",
        help = "Leave the dependencies, plugins and formatting alone after writing: don't install, add the plugins the new code uses, or format it"
    )]
    pub(crate) no_install: bool,
    #[command(flatten)]
    pub(crate) printed: GeneratePrinted,
}

#[derive(Args)]
pub(crate) struct GeneratePrinted {
    #[arg(
        long,
        help = "Print JSON for other tools: the generators with their variables, or what was or would be written; asks nothing"
    )]
    pub(crate) json: bool,
    #[arg(
        long,
        conflicts_with_all = ["generator", "json"],
        help = "Print the Generate form the editor extensions show, as one HTML page"
    )]
    pub(crate) html: bool,
}

#[derive(Args, Default)]
pub(crate) struct CreateOptions {
    #[arg(
        value_name = "FOLDER",
        help = "The new or empty folder to create the monorepo in"
    )]
    pub(crate) folder: Option<PathBuf>,
    #[arg(long, value_name = "NAME", help = "The template to start from")]
    pub(crate) template: Option<String>,
    #[arg(
        long,
        alias = "pm",
        value_name = "NAME",
        help = "The package manager the monorepo uses"
    )]
    pub(crate) package_manager: Option<Manager>,
    #[arg(long, value_name = "NAME", help = "The linter every project uses")]
    pub(crate) linter: Option<LinterChoice>,
    #[arg(
        long,
        value_name = "NAME",
        help = "The formatter every project uses; Biome formats by itself"
    )]
    pub(crate) formatter: Option<FormatterChoice>,
    #[arg(
        long,
        value_name = "SERVICE",
        help = "Write a CI workflow for this service"
    )]
    pub(crate) ci: Option<Ci>,
    #[arg(long, help = "Don't set up a Git repository")]
    pub(crate) no_git: bool,
    #[arg(long, help = "Don't install the dependencies")]
    pub(crate) no_install: bool,
    #[arg(
        short = 'y',
        long,
        help = "Ask nothing, and use the defaults for whatever isn't given"
    )]
    pub(crate) yes: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Manager {
    Pnpm,
    Npm,
    Yarn,
    Bun,
    Nub,
    Aube,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum LinterChoice {
    #[value(
        name = "oxlint-eslint",
        help = "Oxlint, then ESLint for the rules Oxlint doesn't have"
    )]
    OxlintEslint,
    #[value(help = "Oxlint alone")]
    Oxlint,
    #[value(help = "ESLint alone")]
    Eslint,
    #[value(help = "Biome, which also formats")]
    Biome,
    #[value(help = "No linter")]
    None,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum FormatterChoice {
    Prettier,
    Oxfmt,
    None,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Ci {
    Github,
    Gitlab,
    Bitbucket,
    None,
}

#[derive(Subcommand)]
pub(crate) enum Setup {
    #[command(
        about = "Write the MCP configuration and guidance for AI coding agents into the repository, so they can use Axle's tools"
    )]
    Agents {
        #[arg(long, value_name = "AGENT", help = "Set up only this agent")]
        agent: Option<Agent>,
        #[arg(long, help = "Show the changes as a diff, and write nothing")]
        dry_run: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum Agent {
    #[value(help = "Claude Code, in .mcp.json and .claude/skills/axle/SKILL.md")]
    Claude,
    #[value(help = "Cursor, in .cursor/mcp.json and AGENTS.md")]
    Cursor,
    #[value(help = "GitHub Copilot in VS Code, in .vscode/mcp.json and AGENTS.md")]
    Vscode,
    #[value(help = "Gemini CLI, in .gemini/settings.json and AGENTS.md")]
    Gemini,
}

#[derive(Subcommand)]
pub(crate) enum Why {
    #[command(
        about = "Explain why a package, task or file is affected by a change, or why it isn't"
    )]
    Affected {
        #[arg(
            value_name = "TARGET",
            help = "The name of a package, one package's task, such as web#build, or a file's path from the repository root"
        )]
        target: String,
        #[command(flatten)]
        compare: Compare,
    },
    #[command(about = "Explain why a task ran instead of coming from the cache")]
    Miss {
        #[arg(value_name = "TASK", help = "One package's task, such as web#build")]
        task: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum CacheAction {
    #[command(about = "Show where the cache is, how big it is and its limits")]
    Status,
    #[command(about = "Remove every cache entry, or those not used for a while")]
    Clean {
        #[arg(
            long,
            value_name = "DURATION",
            value_parser = age,
            help = "Remove only entries not used for this long, such as 7d or 12h"
        )]
        older_than: Option<Age>,
        #[arg(
            long,
            help = "Remove the team's entries from the remote cache instead of the local one"
        )]
        remote: bool,
        #[arg(
            short,
            long,
            requires = "remote",
            help = "Remove them from the remote cache without asking first"
        )]
        yes: bool,
    },
}

#[derive(Args)]
pub(crate) struct Compare {
    #[arg(
        long,
        value_name = "REF",
        help = "Compare with this branch, tag or commit instead of the default base branch"
    )]
    pub(crate) base: Option<String>,
    #[arg(
        long,
        value_name = "REF",
        help = "Compare with this commit instead of the working tree"
    )]
    pub(crate) head: Option<String>,
}

#[derive(Args)]
pub(crate) struct BuildOptions {
    #[arg(
        long,
        conflicts_with = "shard",
        help = "Hand the tasks out to axle agent jobs through the server, instead of running them here"
    )]
    pub(crate) distributed: bool,
    #[arg(
        long,
        value_name = "KEY",
        requires = "distributed",
        help = "The name agents find this build by; defaults to the CI run's id"
    )]
    pub(crate) build_key: Option<String>,
    #[arg(
        long,
        value_name = "COUNT",
        requires = "distributed",
        value_parser = clap::value_parser!(u32).range(2..=256),
        help = "Cut each requested task with split = true into this many pieces, so several agents share its test files"
    )]
    pub(crate) split: Option<u32>,
}

#[derive(Args)]
pub(crate) struct AgentOptions {
    #[arg(
        long,
        value_name = "KEY",
        help = "The build's key; defaults to the CI run's id"
    )]
    pub(crate) key: Option<String>,
    #[arg(
        long,
        help = "The name this agent's tasks are listed under; defaults to the runner's name"
    )]
    pub(crate) name: Option<String>,
    #[arg(
        long,
        value_name = "COUNT",
        default_value = "1",
        help = "How many tasks this agent runs at once"
    )]
    pub(crate) parallel: NonZeroUsize,
    #[arg(
        long,
        value_name = "SECONDS",
        default_value = "600",
        help = "How long to wait for the build to start"
    )]
    pub(crate) wait: u64,
    #[arg(
        long,
        value_name = "TASK",
        help = "Take only tasks with this name, such as build; repeat it for more. Any task by default"
    )]
    pub(crate) only: Vec<String>,
}

#[derive(Args)]
pub(crate) struct RunnerOptions {
    #[arg(
        long,
        value_name = "URL",
        help = "The address of the server that hands out jobs; defaults to AXLE_REMOTE_CACHE_URL"
    )]
    pub(crate) url: Option<String>,
    #[arg(long, help = "The team on the server whose jobs to take")]
    pub(crate) team: Option<String>,
    #[arg(
        long,
        help = "The name this machine is listed under; defaults to its host name"
    )]
    pub(crate) name: Option<String>,
    #[arg(
        long,
        value_name = "FOLDER",
        help = "Where jobs are checked out; defaults to the system's temporary folder"
    )]
    pub(crate) dir: Option<PathBuf>,
    #[arg(long, value_name = "ID", help = "Run this one job, then stop")]
    pub(crate) job: Option<i64>,
    #[arg(long, help = "Stop after one job")]
    pub(crate) once: bool,
}

#[derive(Args)]
pub(crate) struct RunOptions {
    #[arg(
        required = true,
        value_name = "TASK",
        help = "A script such as build, or one package's script such as web#build"
    )]
    pub(crate) tasks: Vec<String>,
    #[arg(
        long,
        value_name = "SELECTOR",
        help = "Run only in some packages, such as web, ./apps/*, web..., ...ui, !docs or [main]"
    )]
    pub(crate) filter: Vec<String>,
    #[arg(
        long,
        help = "Run only in packages a change affects, and the packages that depend on them"
    )]
    pub(crate) affected: bool,
    #[command(flatten)]
    pub(crate) compare: Compare,
    #[arg(long, help = "Run the named tasks without their dependencies")]
    pub(crate) only: bool,
    #[arg(
        long,
        value_name = "NAME",
        help = "Run the variant with this name of each task that has one"
    )]
    pub(crate) variant: Option<String>,
    #[arg(
        long,
        value_name = "INDEX/COUNT",
        value_parser = shard,
        help = "Run only this share of the tasks, such as 2/4 in the second of four CI jobs, splitting tasks with split = true by their test files"
    )]
    pub(crate) shard: Option<Shard>,
    #[command(flatten)]
    pub(crate) build: BuildOptions,
    #[arg(long, value_name = "COUNT", value_parser = concurrency, help = "How many tasks run at once, such as 4 or 50%")]
    pub(crate) concurrency: Option<Concurrency>,
    #[arg(long = "continue", value_name = "MODE", num_args = 0..=1, require_equals = true, default_missing_value = "always", help = "Keep going after a failure")]
    pub(crate) continue_mode: Option<Continue>,
    #[arg(
        long,
        value_name = "ORDER",
        help = "Print lines as they come, or each task's together"
    )]
    pub(crate) log_order: Option<LogOrder>,
    #[arg(long, value_name = "MODE", help = "Which tasks' output to print")]
    pub(crate) output_logs: Option<OutputLogs>,
    #[arg(long, value_name = "FORMAT", num_args = 0..=1, require_equals = true, default_missing_value = "text", help = "Show what would run, and run nothing")]
    pub(crate) dry: Option<DryFormat>,
    #[arg(long, value_name = "MODE", num_args = 0..=1, require_equals = true, default_missing_value = "warn", help = "Report tasks that use files that aren't among their inputs")]
    pub(crate) check_inputs: Option<CheckInputs>,
    #[arg(
        long,
        value_name = "WAY",
        help = "Check inputs by tracing the files tasks read, on Linux, or in a sandbox"
    )]
    pub(crate) check_inputs_with: Option<CheckInputsWith>,
    #[arg(
        long,
        value_name = "UI",
        help = "Show the run in an interactive view, the default, or as labelled lines"
    )]
    pub(crate) ui: Option<Ui>,
    #[arg(long, help = "Print one JSON event per line")]
    pub(crate) json: bool,
    #[arg(
        long,
        value_name = "FILE",
        help = "Also write every task's output and the summary to this file, without colours"
    )]
    pub(crate) log_file: Option<PathBuf>,
    #[command(flatten)]
    pub(crate) records: Records,
    #[command(flatten)]
    pub(crate) caching: Caching,
    #[arg(
        last = true,
        value_name = "ARGUMENTS",
        help = "Passed on to the scripts"
    )]
    pub(crate) arguments: Vec<String>,
    #[arg(skip)]
    pub(crate) exec: Vec<String>,
}

#[derive(Args)]
pub(crate) struct ExecOptions {
    #[arg(
        required = true,
        num_args = 1..,
        trailing_var_arg = true,
        allow_hyphen_values = true,
        value_name = "COMMAND",
        help = "The command to run in each package's folder, with its arguments"
    )]
    pub(crate) command: Vec<String>,
    #[arg(
        long,
        value_name = "SELECTOR",
        help = "Run only in some packages, such as web, ./apps/*, web..., ...ui, !docs or [main]"
    )]
    pub(crate) filter: Vec<String>,
    #[arg(
        long,
        help = "Run only in packages a change affects, and the packages that depend on them"
    )]
    pub(crate) affected: bool,
    #[command(flatten)]
    pub(crate) compare: Compare,
    #[arg(long, value_name = "COUNT", value_parser = concurrency, help = "How many packages run it at once, such as 4 or 50%")]
    pub(crate) concurrency: Option<Concurrency>,
    #[arg(long = "continue", value_name = "MODE", num_args = 0..=1, require_equals = true, default_missing_value = "always", help = "Keep going after a failure")]
    pub(crate) continue_mode: Option<Continue>,
    #[arg(
        long,
        value_name = "ORDER",
        help = "Print lines as they come, or each package's together"
    )]
    pub(crate) log_order: Option<LogOrder>,
    #[arg(long, value_name = "MODE", help = "Which packages' output to print")]
    pub(crate) output_logs: Option<OutputLogs>,
    #[arg(
        long,
        value_name = "UI",
        help = "Show the run in an interactive view, the default, or as labelled lines"
    )]
    pub(crate) ui: Option<Ui>,
    #[arg(long, help = "Print one JSON event per line")]
    pub(crate) json: bool,
    #[arg(
        long,
        value_name = "FILE",
        help = "Also write every task's output and the summary to this file, without colours"
    )]
    pub(crate) log_file: Option<PathBuf>,
    #[arg(
        long,
        conflicts_with_all = ["affected", "ui"],
        help = "Run the command again in the packages whose files change, and the packages that depend on them"
    )]
    pub(crate) watch: bool,
}

impl From<ExecOptions> for RunOptions {
    fn from(options: ExecOptions) -> Self {
        Self {
            filter: options.filter,
            affected: options.affected,
            compare: options.compare,
            concurrency: options.concurrency,
            continue_mode: options.continue_mode,
            log_order: options.log_order,
            output_logs: options.output_logs,
            ui: options.ui,
            json: options.json,
            log_file: options.log_file,
            caching: Caching {
                force: false,
                cache: None,
                env_mode: Some(EnvMode::Loose),
            },
            exec: options.command,
            ..Self::of(vec![axle_task_graph::EXEC.to_owned()])
        }
    }
}

#[derive(Args)]
pub(crate) struct WatchOptions {
    #[arg(
        required = true,
        value_name = "TASK",
        help = "A script such as build, or one package's script such as web#build"
    )]
    pub(crate) tasks: Vec<String>,
    #[arg(
        long,
        value_name = "SELECTOR",
        help = "Run only in some packages, such as web, ./apps/*, web..., ...ui, !docs or [main]"
    )]
    pub(crate) filter: Vec<String>,
    #[arg(long, help = "Run the named tasks without their dependencies")]
    pub(crate) only: bool,
    #[arg(
        long,
        value_name = "NAME",
        help = "Run the variant with this name of each task that has one"
    )]
    pub(crate) variant: Option<String>,
    #[arg(long, value_name = "COUNT", value_parser = concurrency, help = "How many tasks run at once, such as 4 or 50%")]
    pub(crate) concurrency: Option<Concurrency>,
    #[arg(long = "continue", value_name = "MODE", num_args = 0..=1, require_equals = true, default_missing_value = "always", help = "Keep going after a failure")]
    pub(crate) continue_mode: Option<Continue>,
    #[arg(
        long,
        value_name = "ORDER",
        help = "Print lines as they come, or each task's together"
    )]
    pub(crate) log_order: Option<LogOrder>,
    #[arg(long, value_name = "MODE", help = "Which tasks' output to print")]
    pub(crate) output_logs: Option<OutputLogs>,
    #[arg(long, help = "Print one JSON event per line")]
    pub(crate) json: bool,
    #[arg(
        long,
        value_name = "FILE",
        help = "Also write every task's output and the summary to this file, without colours"
    )]
    pub(crate) log_file: Option<PathBuf>,
    #[command(flatten)]
    pub(crate) caching: Caching,
    #[arg(
        last = true,
        value_name = "ARGUMENTS",
        help = "Passed on to the scripts"
    )]
    pub(crate) arguments: Vec<String>,
}

impl RunOptions {
    pub(crate) const fn of(tasks: Vec<String>) -> Self {
        Self {
            tasks,
            filter: Vec::new(),
            affected: false,
            compare: Compare {
                base: None,
                head: None,
            },
            only: false,
            variant: None,
            shard: None,
            build: BuildOptions {
                distributed: false,
                build_key: None,
                split: None,
            },
            concurrency: None,
            continue_mode: None,
            log_order: None,
            output_logs: None,
            dry: None,
            check_inputs: None,
            check_inputs_with: None,
            ui: None,
            json: false,
            log_file: None,
            records: Records {
                profile: None,
                summarize: false,
            },
            caching: Caching {
                force: false,
                cache: None,
                env_mode: None,
            },
            arguments: Vec::new(),
            exec: Vec::new(),
        }
    }
}

impl From<WatchOptions> for RunOptions {
    fn from(options: WatchOptions) -> Self {
        Self {
            filter: options.filter,
            only: options.only,
            variant: options.variant,
            concurrency: options.concurrency,
            continue_mode: options.continue_mode,
            log_order: options.log_order,
            output_logs: options.output_logs,
            ui: Some(Ui::Stream),
            json: options.json,
            log_file: options.log_file,
            caching: options.caching,
            arguments: options.arguments,
            ..Self::of(options.tasks)
        }
    }
}

#[derive(Args)]
pub(crate) struct Records {
    #[arg(long, value_name = "FILE", help = "Write a timeline of the run")]
    pub(crate) profile: Option<PathBuf>,
    #[arg(long, help = "Write a JSON report of the run to .axle/runs")]
    pub(crate) summarize: bool,
}

#[derive(Args)]
pub(crate) struct Caching {
    #[arg(
        long,
        help = "Run every task, ignoring the cache, and store the new results"
    )]
    pub(crate) force: bool,
    #[arg(
        long,
        value_name = "MODE",
        value_parser = cache_mode,
        help = "What the caches may do, such as local:rw,remote:r, or none"
    )]
    pub(crate) cache: Option<CacheMode>,
    #[arg(
        long,
        value_name = "MODE",
        help = "Which environment variables tasks see: only the ones they list, or all"
    )]
    pub(crate) env_mode: Option<EnvMode>,
}

#[derive(Args)]
pub(crate) struct GraphOptions {
    #[arg(
        value_name = "TASK",
        help = "A script such as build, or one package's script such as web#build; without one, the project graph"
    )]
    pub(crate) tasks: Vec<String>,
    #[arg(
        long,
        value_name = "SELECTOR",
        help = "Show only some packages, such as web, ./apps/*, web..., ...ui, !docs or [main]"
    )]
    pub(crate) filter: Vec<String>,
    #[arg(
        long,
        help = "Show only packages a change affects, or in html and svg, highlight them"
    )]
    pub(crate) affected: bool,
    #[command(flatten)]
    pub(crate) compare: Compare,
    #[arg(
        long,
        value_name = "FORMAT",
        default_value = "text",
        help = "How to print the graph"
    )]
    pub(crate) format: GraphFormat,
    #[arg(
        long,
        value_name = "FILE",
        help = "Write the graph to this file instead of printing it"
    )]
    pub(crate) output: Option<PathBuf>,
    #[arg(
        long,
        conflicts_with_all = ["format", "output"],
        help = "Open the graph as an interactive page in the browser"
    )]
    pub(crate) web: bool,
}

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum DryFormat {
    Text,
    Json,
}

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum GraphFormat {
    Text,
    Dot,
    Mermaid,
    Json,
    Html,
    Svg,
}

pub(crate) fn cores() -> NonZeroUsize {
    thread::available_parallelism().unwrap_or(NonZeroUsize::MIN)
}

pub(crate) fn cache_mode(text: &str) -> Result<CacheMode, String> {
    CacheMode::parse(text).ok_or_else(|| format!("use {CACHE_VALUES}"))
}

fn concurrency(text: &str) -> Result<Concurrency, String> {
    Concurrency::parse(text).ok_or_else(|| format!("use {CONCURRENCY_VALUES}"))
}

fn shard(text: &str) -> Result<Shard, String> {
    Shard::parse(text).ok_or_else(|| {
        "use the shard's number and how many there are, such as 2/4, with the number from 1 up to the count"
            .to_owned()
    })
}

fn missing(argument: &str, command: &str, why_miss: bool) -> Failed {
    match argument {
        "<TASK>" if why_miss => Failed::new(
            "no-task-named",
            &"no task was named",
            "Name a task, such as axle why miss web#build.",
        ),
        _ if argument.starts_with("<COMMAND>") => Failed::new(
            "no-command-given",
            &"no command was given",
            "Name the command to run in each package, such as axle exec -- npx tsc --noEmit.",
        ),
        "<PACKAGE>" => Failed::new(
            "no-package-named",
            &"no package was named",
            "Name a package, such as axle show web.",
        ),
        "<TARGET>" => Failed::new(
            "no-package-named",
            &"no package or task was named",
            "Name a package or one package's task, such as axle why affected web or axle why affected web#build.",
        ),
        "<TASK>" | "<TASK>..." => Failed::new(
            "no-task-named",
            &"no task was named",
            "Name at least one script, such as axle run build.",
        ),
        _ => Failed::new(
            "missing-argument",
            &format!("axle {command} needs {argument}"),
            format!("Run axle {command} --help to see what it takes."),
        ),
    }
}

fn context(error: &clap::Error, kind: ContextKind) -> Option<String> {
    match error.get(kind) {
        Some(ContextValue::String(text)) => Some(text.clone()),
        Some(ContextValue::Strings(texts)) => Some(texts.join(", ")),
        _ => None,
    }
}

pub(crate) fn report(error: &clap::Error) -> ExitCode {
    let argument = context(error, ContextKind::InvalidArg).unwrap_or_default();
    let argument = argument
        .split([' ', '['])
        .next()
        .unwrap_or_default()
        .trim_end_matches(',');
    let given: Vec<String> = env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .take_while(|argument| argument != "--")
        .collect();
    let why_miss = matches!(given.as_slice(), [why, miss, ..] if why == "why" && miss == "miss");
    let (place, command) = command_path(&given);
    let help = if place.is_empty() {
        "Run axle --help to see the commands you can use.".to_owned()
    } else {
        format!("Run axle {place} --help to see what it takes.")
    };
    let suggested = |meant: Option<String>| {
        meant.map_or_else(
            || help.clone(),
            |meant| format!("Did you mean {meant}? {help}"),
        )
    };
    let failed = match error.kind() {
        ErrorKind::DisplayHelp => {
            let _ = error.print();
            return ExitCode::SUCCESS;
        }
        ErrorKind::UnknownArgument => Failed::new(
            "unknown-argument",
            &format!("unknown argument '{argument}'"),
            suggested(closest_option(&command, argument)),
        ),
        ErrorKind::InvalidSubcommand => {
            let unknown = context(error, ContextKind::InvalidSubcommand).unwrap_or_default();
            let meant = closest::to(
                &unknown,
                command.get_subcommands().map(clap::Command::get_name),
            )
            .map(|meant| format!("axle {}", [place.as_str(), &meant].join(" ").trim_start()));
            Failed::new(
                "unknown-argument",
                &format!("unknown command '{unknown}'"),
                suggested(meant),
            )
        }
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => {
            invalid_value(error, argument, help)
        }
        ErrorKind::MissingRequiredArgument => missing(argument, &place, why_miss),
        _ => Failed::new(
            "unknown-argument",
            &error
                .to_string()
                .lines()
                .next()
                .unwrap_or_default()
                .trim_start_matches("error: ")
                .to_owned(),
            help,
        ),
    };
    show(&given, &failed);
    ExitCode::FAILURE
}

fn command_path(given: &[String]) -> (String, clap::Command) {
    let mut command = Arguments::command();
    let mut path = Vec::new();
    for argument in given {
        let Some(found) = command.find_subcommand(argument).cloned() else {
            break;
        };
        path.push(found.get_name().to_owned());
        command = found;
    }
    (path.join(" "), command)
}

fn closest_option(command: &clap::Command, argument: &str) -> Option<String> {
    let name = argument.strip_prefix("--")?;
    closest::to(
        name,
        command.get_arguments().filter_map(clap::Arg::get_long),
    )
    .map(|long| format!("--{long}"))
}

fn invalid_value(error: &clap::Error, argument: &str, help: String) -> Failed {
    let value = context(error, ContextKind::InvalidValue).unwrap_or_default();
    let allowed = context(error, ContextKind::ValidValue).filter(|allowed| !allowed.is_empty());
    let message = if value.is_empty() {
        format!("{argument} needs a value")
    } else {
        format!("'{value}' isn't a value for {argument}")
    };
    let hint = match (allowed, argument) {
        (Some(allowed), _) => format!("Use one of: {allowed}."),
        (None, "--concurrency") => format!("Use {CONCURRENCY_VALUES}."),
        (None, "--cache") => format!("Use {CACHE_VALUES}."),
        (None, "--pre") => {
            "Name the pre-release with a letter, then letters, digits or -, such as beta or rc."
                .to_owned()
        }
        (None, "--older-than") => format!("Use {AGE_VALUES}."),
        (None, _) => help,
    };
    Failed::new("invalid-value", &message, hint)
}

fn show(given: &[String], failed: &Failed) {
    let has = |option: &str| given.iter().any(|argument| argument == option);
    match given.first().map(String::as_str) {
        Some("list" | "affected" | "show") if has("--json") => {
            output::json_error(None, None, failed.code, &failed.message, &failed.hint);
        }
        Some("graph")
            if has("--format=json")
                || given.windows(2).any(|pair| pair == ["--format", "json"]) =>
        {
            output::json_error(None, None, failed.code, &failed.message, &failed.hint);
        }
        Some("run" | "exec") => run::error(has("--json") || has("--dry=json"), failed),
        _ => axle_ui::error(&failed.message, &failed.hint),
    }
}

fn age(text: &str) -> Result<Age, String> {
    Age::parse(text).ok_or_else(|| format!("use {AGE_VALUES}"))
}

impl From<&Compare> for axle_engine::compare::Compare {
    fn from(compare: &Compare) -> Self {
        Self {
            base: compare.base.clone(),
            head: compare.head.clone(),
        }
    }
}

#[derive(Args)]
pub(crate) struct ListOptions {
    #[arg(long, help = "Print the list as JSON, for other tools to read")]
    pub(crate) json: bool,
    #[arg(
        long,
        value_name = "TASK",
        num_args = 0..,
        help = "List tasks instead of packages, all of them or only these scripts"
    )]
    pub(crate) tasks: Option<Vec<String>>,
    #[arg(
        long,
        value_name = "SELECTOR",
        help = "List only some packages, such as web, ./apps/*, web..., ...ui, !docs or [main]"
    )]
    pub(crate) filter: Vec<String>,
    #[arg(
        long,
        help = "List only packages a change affects, and the packages that depend on them"
    )]
    pub(crate) affected: bool,
    #[command(flatten)]
    pub(crate) compare: Compare,
}

#[derive(Args)]
pub(crate) struct BoundariesOptions {
    #[arg(long, help = "Print the problems as JSON, for other tools to read")]
    pub(crate) json: bool,
    #[arg(
        long,
        value_name = "SELECTOR",
        help = "Check only some packages, such as web, ./apps/*, web..., ...ui, !docs or [main]"
    )]
    pub(crate) filter: Vec<String>,
    #[arg(
        long,
        help = "Check only packages a change affects, and the packages that depend on them"
    )]
    pub(crate) affected: bool,
    #[command(flatten)]
    pub(crate) compare: Compare,
}

#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub(crate) struct ReleaseOptions {
    #[command(subcommand)]
    pub(crate) action: Option<ReleaseAction>,
    #[arg(
        long,
        help = "Show the new versions and changelogs, and change nothing"
    )]
    pub(crate) dry_run: bool,
    #[arg(
        long,
        value_name = "NAME",
        value_parser = pre_release,
        conflicts_with = "graduate",
        help = "Release pre-releases such as 1.3.0-beta.0, named NAME, published under the npm tag NAME"
    )]
    pub(crate) pre: Option<String>,
    #[arg(
        long,
        help = "Give each package that's on a pre-release its stable version"
    )]
    pub(crate) graduate: bool,
    #[arg(
        long,
        value_name = "NAME",
        help = "Release only the packages of this group from [[release.groups]]"
    )]
    pub(crate) group: Option<String>,
}

fn pre_release(text: &str) -> Result<String, String> {
    axle_engine::release::identifier(text).map(|()| text.to_owned())
}

#[derive(Subcommand)]
pub(crate) enum ReleaseAction {
    #[command(about = "Write a change file in .changes for the next release")]
    Add {
        #[arg(
            value_name = "PACKAGE=BUMP",
            required = true,
            help = "Each package the change bumps, and how: patch, minor or major, such as ui=minor"
        )]
        packages: Vec<String>,
        #[arg(
            long,
            short,
            value_name = "TEXT",
            help = "What changed, for the changelog"
        )]
        message: String,
    },
    #[command(
        about = "Publish the packages released at this commit, and create their GitHub or GitLab releases"
    )]
    Publish {
        #[arg(long, help = "Show what would be published, and publish nothing")]
        dry_run: bool,
    },
}
