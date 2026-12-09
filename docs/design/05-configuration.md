# Design: configuration

Axle needs no configuration, but a repository can say exactly what its tasks are: what each waits for, which files it reads, what it makes, how it runs, and which folders outside the JavaScript workspace are projects too. It extends the `axle.toml` whose first keys the [local cache](04-local-cache.md) reads, and those keep their meaning.

## What the user sees

A repository with no `axle.toml` works without one. With one at the root:

```toml
#:schema ./node_modules/@axle-rs/axle/axle.schema.json

projects = ["services/*"]
globalInputs = ["tsconfig.base.json", ".nvmrc"]

[inputs]
default = ["**/*"]
production = ["default", "!**/*.test.ts", "!**/*.stories.tsx"]

[tasks.build]
dependsOn = ["^build", "codegen"]
inputs = ["production", "^production"]
outputs = ["dist/**"]

[tasks.test]
dependsOn = ["build"]
inputs = ["default", "^production"]

[tasks.dev]
persistent = true
with = ["api#dev"]

[tasks.e2e]
dependsOn = ["api#dev"]
exclusive = true

[run]
concurrency = 8

[cache]
dir = ".axle/cache"
maxSize = "20GB"
```

A package adds or overrides settings for itself in its own `axle.toml`:

```toml
# packages/web/axle.toml
tags = ["app", "frontend"]

[tasks.build]
outputs = ["...", ".next/**", "!.next/cache/**"]

[tasks.build.variants.dev]
arguments = ["--mode", "development"]
setEnv = { NODE_ENV = "development" }
```

A folder in any language becomes a project:

```toml
# services/api/axle.toml
name = "api"
implicitDependencies = ["@acme/schema"]

[tasks.build]
command = "go build -o bin/api ./cmd/api"
outputs = ["bin/**"]

[tasks.dev]
command = "go run ./cmd/api"
persistent = true
ready = { url = "http://localhost:8080/health" }
```

`axle run build` then builds the Go service after `@acme/schema`, caches it like any package, and `axle run build --affected` skips it when nothing it reads has changed. `axle run e2e` starts `api#dev`, waits until its health check answers, then runs the end-to-end tests alone.

To see where every setting of a task came from:

```sh
axle show web
```

```
web (packages/web), a pnpm package, tags app and frontend

build
  command        vite build                                  package.json
  dependsOn      ^build, codegen                             axle.toml:9
  inputs         production, ^production                     axle.toml:10
  outputs        dist/**, .next/**, !.next/cache/**          packages/web/axle.toml:4, adds to axle.toml:11
  variants       dev                                         packages/web/axle.toml:6
  cache          true                                        default
```

### The commands

| Command                            | What it does                                                            |
| ---------------------------------- | ----------------------------------------------------------------------- |
| `axle show <project> [--json]`     | prints a project's final configuration and where each setting came from |
| `axle run <task> --variant <name>` | runs the named variant of each task that has it                         |
| `axle run <task> --check-inputs`   | notices tasks that use files that aren't their inputs                   |
| `axle init`                        | adds Axle to an existing repository                                     |

Every option of `axle run` that a repository would want to fix, such as `--concurrency`, also comes from `[run]` in `axle.toml` and from an `AXLE_*` variable such as `AXLE_CONCURRENCY`. A flag wins over a variable, and a variable over the file.

## Rules

### Where settings come from

From weakest to strongest:

1. Axle's defaults, which are how it behaves with no `axle.toml`.
2. Presets named in `extends`, in order, each overriding the one before.
3. The root `axle.toml`. `[tasks.<script>]` there applies to that script in every project, so it is the place for task defaults.
4. The project's own `axle.toml`, next to its `package.json` or in its folder.
5. The variant chosen with `--variant`, for the tasks that have it.
6. For `[run]` and `[cache]`, an `AXLE_*` variable, then a flag.

- A setting that isn't a list replaces the weaker one.
- **A list replaces the weaker list too**, unless it contains `"..."`, which stands for the weaker list at that place: `outputs = ["...", ".next/**"]` adds to the root's outputs. The [decisions](#decisions) say why.
- Tables, such as `ready` or `setEnv`, merge key by key.
- `axle show` prints the result and, for each setting, the file and line it came from, or `default`.

### Tasks

| Key                     | Meaning                                                                                                                                                             |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `description`           | what the task does, shown by `axle list --tasks`, `axle show`, the editors, the terminal UI and the MCP server; a variant keeps its task's                          |
| `command`               | what to run, through the system's shell; required for a configured project, and for a package it replaces the `package.json` script                                 |
| `arguments`             | arguments added after the command or script                                                                                                                         |
| `dependsOn`             | the tasks this one waits for: `^build` for `build` in every project it depends on, `codegen` for another task of the same project, `api#dev` for one project's task |
| `inputs`                | the files whose change makes the task run again; see [inputs](#inputs)                                                                                              |
| `outputs`               | the files the task makes, as for the [local cache](04-local-cache.md#outputs), also with `{root}/`                                                                  |
| `env`, `passThroughEnv` | the variables the task reads, as for the [local cache](04-local-cache.md#environment)                                                                               |
| `setEnv`                | variables set to a fixed value for this task; they change the hash                                                                                                  |
| `cache`                 | `false` means the task always runs and is never stored                                                                                                              |
| `persistent`            | the task runs until stopped, such as a dev server; nothing waits for it to end                                                                                      |
| `with`                  | tasks started alongside a persistent task and stopped with it                                                                                                       |
| `ready`                 | when a persistent task counts as started: `{ port = 3000 }`, `{ url = "…" }` or `{ log = "…" }`, with `timeout`, 180 seconds by default                             |
| `exclusive`             | the task never runs at the same time as another task                                                                                                                |
| `interactive`           | the task reads from the terminal: it gets standard input, runs alone and is never cached                                                                            |
| `retries`               | how many more times a task that fails runs again; one that passes only on a later try is a warning                                                                  |
| `timeout`               | how long a task that ends may run, such as `"10m"`, before Axle stops it and fails it                                                                               |
| `variants.<name>`       | a table of the keys above that applies over the task when `--variant <name>` is given                                                                               |

- Without `dependsOn`, a task waits for `^<itself>`. With it, only what it lists. Tasks named together in one command, as in `axle run lint build`, wait for each other when `dependsOn` says so.
- Without `persistent`, the names `dev`, `start`, `serve`, `preview` and `watch` mean persistent, so a repository without settings keeps working. `persistent = false` turns that off for a script that ends.
- A task waiting for a persistent task waits until it is ready, so a persistent task without `ready` can't be in another task's `dependsOn`; that is an error naming both tasks. A ready check that doesn't pass in time fails the task with what it was waiting for.
- Persistent tasks are never cached and don't count towards `--concurrency`.
- `timeout` applies only to tasks that end, and `retries` not to interactive tasks. A try that times out is retried like one that fails. Each try clears the output kept for the cache, so only the try that passed is stored. A plugin doesn't batch a task with either key, since one task's retries or limit would hold up the whole batch.
- A variant's name is part of the task's hash, so `build` and `build --variant dev` are stored apart.
- A `dependsOn` entry naming a task no project has is an error. An entry `^lint` where some dependencies have no `lint` is fine; they pass their dependencies through, as transit packages do.

### Inputs

Without `inputs`, a task's files are the [local cache](04-local-cache.md#what-goes-into-the-hash)'s: every file in its folder that Git tracks or would track, and every file outside every project.

| Entry                            | Means                                                                               |
| -------------------------------- | ----------------------------------------------------------------------------------- |
| `src/**/*.ts`                    | files in the project's folder matching the glob; `!` leaves files out               |
| `{root}/tools/*.js`              | files from the repository root                                                      |
| `production`                     | a named set from `[inputs]`, which can itself use globs and other sets              |
| `^production`                    | that set in every project this one depends on, instead of their whole folder        |
| `^outputs`                       | the outputs of the tasks this one waits for, instead of their hashes                |
| `{ command = "node --version" }` | the output of a command; see [inputs from a command's output](16-command-inputs.md) |

- `[inputs]` at the root names reusable sets. `default` is defined by Axle as every file in the folder; a repository can redefine it.
- `globalInputs` at the root lists the files outside projects that count for every task, instead of every such file. Without it, every such file counts.
- The lockfile, the environment, the command and where the task runs still count, whatever `inputs` says.
- **`^outputs`:** a task whose dependencies' output didn't change doesn't run again, even if their source did, such as a library whose type declarations stayed the same after an internal edit. Its hash can only be worked out once those dependencies have finished, so `--dry` shows it as "after dependencies".
- Outputs found without `outputs` are still found per folder, but a task using `^outputs` needs its dependencies to declare `outputs`, which is an error otherwise: found outputs come too late to hash.

### Task-level affected

- With `inputs` declared, `--affected` runs a task only when a changed file is one of its inputs, or when a task it waits for runs. A README change doesn't rerun tests whose inputs leave it out.
- Without `inputs`, a task is affected when its [project is](03-affected-projects.md).
- `affected = "projects"` at the root goes back to project-level affected for every task. `axle why affected` names the input that matched.
- Within an affected task, `{changedFiles}` and `{testFiles}` in `arguments` pass it the files of the change: [test impact](20-test-impact.md).

### Projects

- `projects` at the root lists globs of folders that hold an `axle.toml` with a `name`. They join the task graph, the cache, `--affected` and filters exactly like workspace packages. Axle doesn't search the whole repository for them; the [decisions](#decisions) say why.
- A configured project's tasks need `command`. They run in its folder through the system's shell, `sh` or `cmd`, with the same environment rules as scripts.
- `implicitDependencies` lists projects this one depends on that Axle can't see, by name. It works for packages too, and `!name` removes a dependency Axle found.
- `tags` label a project. Filters take `tag:frontend`, and [boundaries](13-boundaries.md) check dependencies between tags.
- A configured project with the same name as a package, or two projects with one name, is an error naming both folders.
- `axle list` shows configured projects with their kind and tags.

### Run and cache settings

| Key                              | Flag and variable                                  |
| -------------------------------- | -------------------------------------------------- |
| `run.concurrency`                | `--concurrency`, `AXLE_CONCURRENCY`                |
| `run.continue`                   | `--continue`, `AXLE_CONTINUE`                      |
| `run.logOrder`, `run.outputLogs` | `--log-order`, `--output-logs`, and their `AXLE_*` |
| `run.envMode`                    | `--env-mode`, `AXLE_ENV_MODE`                      |
| `run.checkInputs`                | `--check-inputs`, `AXLE_CHECK_INPUTS`              |
| `run.checkInputsWith`            | `--check-inputs-with`, `AXLE_CHECK_INPUTS_WITH`    |
| `run.ui`                         | `--ui`, `AXLE_UI`                                  |
| `cache.mode`                     | `--cache`, `AXLE_CACHE`                            |
| `cache.dir`                      | `AXLE_CACHE_DIR`                                   |
| `cache.maxAge`, `cache.maxSize`  | `AXLE_CACHE_MAX_AGE`, `AXLE_CACHE_MAX_SIZE`        |

- A relative `cache.dir` is relative to the repository root, and Axle puts a `.gitignore` in it so it is never committed, but only while the folder holds nothing but the cache, so a folder of the user's own files is never hidden from Git. This suits a CI service that saves a folder between runs.
- `axle cache status` shows where each limit came from.

### Hooks

```toml
[hooks]
before = ["node scripts/login.mjs"]
after = ["node scripts/upload-report.mjs"]
```

- `before` commands run at the root, in order, before any task. If one fails, nothing runs and the run fails with its exit code.
- `after` commands run when the run ends, whether it passed or not, with `AXLE_RUN_STATUS` set to `passed`, `failed` or `stopped`, and `AXLE_RUN_REPORT` set when `--summarize` wrote a report. A failing `after` command is a warning.
- Hooks don't run for `--dry`, `axle show` or `axle why`.

### Presets

- `extends = ["@acme/axle-preset", "./config/base.toml"]` at the root. A package name is found the way Node finds it from the root, and its `axle.toml` is read; a path is read as it is.
- A preset can extend others. A preset that extends itself, directly or not, is an error showing the chain.
- A preset can hold anything a root `axle.toml` can, except `projects` and `extends` of the repository it is used in.
- A preset that isn't installed is an error that says to install it with the repository's package manager.

### The JSON Schema

- Axle's types generate `axle.schema.json`, and a test fails if the committed file is out of date.
- The `@axle-rs/axle` package ships it, so the `#:schema` line that `axle init` writes works offline, in editors that read it.
- Errors name the file, the line and column, what was expected and, for an unknown key, the keys allowed there.

### Noticing undeclared inputs

- `axle run --check-inputs`, or `checkInputs = "warn"` or `"error"` under `[run]`, follows the files each task opens while it runs. A file that isn't one of its inputs, isn't in `node_modules` or the system's folders, and isn't one of its outputs is reported once, with the task and the file.
- With `"error"`, the task fails instead, so CI can keep inputs honest.
- Tasks restored from the cache aren't checked, since they don't run.
- On Linux it follows the task's processes through the system's debugging interface, which makes tasks noticeably slower, so it is off by default. On macOS and Windows, which have no such interface open to Axle, it runs each task a second time in a copy of the repository holding only what the task declares, and reports the task if it fails there or writes different outputs. `checkInputsWith = "sandbox"` does that on Linux too. [Checking inputs in a sandbox](19-input-check-sandbox.md) has the design, and the [decisions](#decisions) say why.

### `axle init`

- Finds the repository and package manager, writes an `axle.toml` with the `#:schema` line and the settings it can tell are needed, adds `@axle-rs/axle` to the root `package.json`'s `devDependencies`, keeping the file's formatting, and adds `.axle/` to `.gitignore`. It then names the install command to run, rather than running the package manager itself, so `--dry-run` can show every change and nothing is installed by surprise.
- It never overwrites: an existing `axle.toml` is an error, and `--force` replaces it.

### Errors and warnings

| Problem                                                 | Kind              | Message names                                                            |
| ------------------------------------------------------- | ----------------- | ------------------------------------------------------------------------ |
| An `axle.toml` has an unknown key or a wrong value      | error             | the file, the line and column, and what is allowed                       |
| `dependsOn` names a task no project has                 | error             | the file, the line and the closest task                                  |
| A task waits for a persistent task that has no `ready`  | error             | both tasks                                                               |
| A ready check doesn't pass in time                      | error             | the task and what it waited for                                          |
| A configured project's task has no `command`            | error             | the file and the task                                                    |
| Two projects have the same name                         | error             | the name and both folders                                                |
| A `projects` glob matches no folder with an `axle.toml` | warning           | the glob                                                                 |
| A preset isn't installed or extends itself              | error             | the preset, and the chain for a loop                                     |
| `--variant` names a variant no selected task has        | error             | the variant and the variants that exist                                  |
| `^outputs` is used but a dependency has no `outputs`    | error             | both tasks                                                               |
| A command among the inputs can't start or fails         | error             | the command, its exit code and the first line it wrote to standard error |
| A `before` hook fails                                   | error             | the command and its exit code                                            |
| An `after` hook fails                                   | warning           | the command and its exit code                                            |
| A task read a file that isn't one of its inputs         | warning, or error | the task and the file                                                    |
| A task fails or differs with only its inputs            | warning, or error | the task, and the output that differs                                    |
| Tracing inputs on macOS or Windows                      | error             | the system                                                               |
| `axle init` finds an `axle.toml` already                | error             | the file, and `--force`                                                  |

Each gets a hint and a page under Messages.

## Code

- **`axle-config`** reads the root file, presets and every project's file, merges them by the order above, and keeps, for each value, the file and line it came from. It also generates the JSON Schema.
- **`axle-repository`** adds configured projects from `projects`, with tags and `implicitDependencies`, next to workspace packages.
- **`axle-task-graph`** builds the graph from `dependsOn`, with persistent tasks, `with`, `exclusive`, `interactive` and variants, and works out task-level affected.
- **`axle-hash`** resolves `inputs`, named sets, `^` sets, `{root}/` and `globalInputs` into each task's files, and hashes tasks using `^outputs` when their dependencies finish.
- **`axle-run`** runs commands through the shell, waits for ready checks, keeps exclusive and interactive tasks alone, and runs hooks.
- **`axle-cache`** takes its folder and limits from the settings.
- **`axle-task-access`** follows the files a task's processes open, on Linux, and makes the copy of the repository a task runs in again elsewhere.
- **`axle-cli`** reads `[run]` and the `AXLE_*` variables, and adds `axle show`, `axle init`, `--variant`, `--check-inputs` and `--check-inputs-with`.
- **`npm/axle`** ships `axle.schema.json`.

```rust
// axle-config
pub struct Config { pub root: Settings, pub projects: Vec<ProjectConfig>, /* … */ }
pub struct Sourced<T> { pub value: T, pub from: Source }
pub enum Source { Default, File { path: RelativePath, line: usize }, Variable(&'static str), Flag }
pub fn read(root: &Path, projects: &[RelativePath]) -> Result<Config, Error>
pub fn schema() -> serde_json::Value

// axle-task-access
pub struct Traced { pub stdout: Option<ChildStdout>, pub stderr: Option<ChildStderr>, /* … */ }
impl Traced {
    pub fn spawn(command: Command) -> io::Result<Self>
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>>
    pub fn into_files(self) -> BTreeSet<PathBuf>
}
pub struct Sandbox { /* … */ }
impl Sandbox {
    pub fn new(real: &Path, files: &BTreeSet<String>) -> io::Result<Self>
    pub fn root(&self) -> &Path
    pub fn same(&self, file: &str) -> bool
}
```

Crates, each at its latest version and checked by `cargo deny`:

- `schemars` to generate the JSON Schema from the same types that read the file.
- A maintained `ptrace` wrapper, such as `pete`, for following file access on Linux, and `junction` for linking installed packages into a copy of the repository on Windows.
- `toml` to read. `axle init` writes with `toml_edit`, edits `package.json` in place with `jsonc-parser`, which also reads the other tools' JSON files with their comments, and shows `--dry-run` diffs with `similar`, following the [foundations](foundations.md#editing-files).

## Tests

- **Every key:** a fixture for each key showing its effect, and its error for a wrong value, each with its message.
- **Merging:** defaults, a preset, the root file, a package file, a variant, a variable and a flag, each overriding the one before; lists replacing and `"..."` adding; `axle show` naming each source.
- **Unchanged defaults:** every fixture without an `axle.toml` runs the same with one that spells out the defaults.
- **Task graph:** `dependsOn` with `^`, same-project and one-project tasks; tasks named together that depend on each other; persistent tasks with each kind of ready check, a timeout and `with`; exclusive and interactive tasks.
- **Inputs:** for each kind of entry, a change inside the inputs misses and a change outside them hits; `^outputs` hits when a dependency's source changed but its output didn't.
- **Affected:** task-level affected skips a task whose inputs a change misses, and `affected = "projects"` goes back.
- **Projects in any language:** a repository mixing JavaScript packages with a configured project, run, cached, restored and affected like the packages, on Windows, macOS and Linux.
- **Hooks and presets:** a failing `before`, an `after` after a failure, a preset from `node_modules`, a chain and a loop.
- **Undeclared inputs:** on Linux, a task reading an undeclared file is reported, and with `"error"` fails. On every system, with the sandbox, a task that fails or writes different outputs with only its inputs is reported, and one that declares them isn't.
- **`axle init`:** for a fixture of each package manager, the result runs the same tasks in the same order as before.
- **The schema:** the committed file matches the generated one, and every fixture's `axle.toml` validates against it.

### Speed

- Reading and merging `axle.toml` for 1,000 projects, each with its own file, takes under 50 ms.
- The budgets for discovery, planning, affected and hashing still hold with an `axle.toml` that sets every task.

## Out of scope

- Switching between interactive tasks: the [terminal UI](06-terminal-ui.md).
- Completion and checking of `axle.toml` while typing in an editor, beyond the schema: the [editor extensions](07-editor-extensions.md).
- Tasks inferred from other tools' config files and projects found by [plugins](08-plugins.md).
- Rules about which tags may depend on which: [boundaries](13-boundaries.md).

## Decisions

1. **A list replaces the inherited list unless it says `"..."`.** Replacing by default is what a package that sets `outputs` almost always wants, and `"..."` makes adding explicit and visible where it happens. The other choice, adding by default, leaves no way to drop an inherited entry without a second key.
2. **Configured projects are listed with `projects` globs, not found by searching the repository.** Searching every folder for `axle.toml` would read `node_modules` and build output on every run and break the discovery budget, and a stray file in a fixture or a vendored repository would silently become a project.
3. **Configured commands run through the system's shell**, `sh` on macOS and Linux and `cmd` on Windows, as package managers run `package.json` scripts. Pipes and `&&` then work as people expect, and a command can be copied from a terminal. A command that must behave the same everywhere can call a script file.
4. **`^outputs` tasks are hashed when their dependencies finish.** It is the only way to know what the dependencies made. Everything else is still hashed before the run starts, so the cost falls only on tasks that ask for it.
5. **Noticing undeclared inputs is opt-in, traced on Linux and checked in a sandbox elsewhere.** Following every file a process opens slows tasks down several times on Linux, so it belongs in a check run, such as a nightly CI job, rather than every run. On macOS it needs root or an entitlement, and on Windows administrator rights, neither of which a command-line tool installed from npm can count on. So macOS and Windows run each task again in a copy of the repository holding only its inputs instead, which notices fewer problems and costs a second run, but needs nothing special; [checking inputs in a sandbox](19-input-check-sandbox.md#decisions) has its own decisions.
6. **`axle init` doesn't translate another build tool's settings.** Axle reads packages, scripts and dependencies from the files the package manager already uses, and plugins add tasks from tool config files, so most repositories need little in `axle.toml`. A translator for each tool's format would be a large part of Axle to keep in step with tools that change, for settings written once.
7. **The JSON Schema is generated from Axle's own types and shipped in the npm package.** Writing it by hand would drift from the reader. Shipping it means the `#:schema` line works offline and matches the installed version; the website publishes it too once a version is released.
8. **A package's settings live in its own `axle.toml`, and the root file's `[tasks.<script>]` holds the defaults for every project.** One place per project is easier to find than settings for one package spread across the root file as `web#build` keys, and a package moved to another repository takes its settings with it.
9. **A task's description is a setting like any other, and a variant has none of its own.** It merges like `command`, the strongest file winning, so the root can describe a script for every package and a package can say more, and a plugin can describe the tasks it adds. It describes what the task does, which a variant doesn't change, so a variant keeps its task's and setting one is an error. It leaves the hash alone, and JSON gives `null` without one, as for `command`, so tools needn't check whether the key is there.
