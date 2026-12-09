● | ● |# Design: foundations ● | ● | ● |
● | ● | ● | ● | ● |
● | ● |Each of the other designs looks at one feature, and the first few each reshaped the pieces the one before had built: the workspace model, the configuration reader, the run loop and the JSON Axle prints. The later ones lean on those same pieces much harder. A terminal UI, an editor, watch mode, a daemon and an MCP server all run tasks and read the repository. Plugins add projects and tasks. The remote cache, releases and pruning all depend on what a hash or a lockfile means. | ● | ● |
● | | ● | ● | |
| |This document settles those shared shapes once. Each feature's design builds on them instead of changing them, and anything that can't fit is a change to this document. ● | | |
● | | ● | ● | |
● | |Nothing here is built ahead of the feature that uses it, since unused code is dead code. What's settled is where each thing goes and what shape it takes, so a feature adds to the code instead of moving it around. ● | ● | |
| | | | |
| |## Where each design touches shared code | ● | ● |
● | | ● | ● | |
The columns are the designs, by their number, from [configuration](05-configuration.md) to [the plugins for other ecosystems](21-ecosystem-plugins.md).

| Shared piece           | 05  | 06  | 07  | 08  | 09  | 10  | 11  | 12  | 13  | 14  | 15  | 16  | 17  | 18  | 19  | 20  | 21  |
| ---------------------- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Loading the repository | ●   |     | ●   | ●   | ●   |     | ●   | ●   | ●   | ●   | ●   | ●   | ●   | ●   | ●   | ●   | ●   |
| Configuration keys     | ●   | ●   |     | ●   | ●   | ●   |     | ●   | ●   | ●   |     | ●   | ●   |     | ●   | ●   | ●   |
| Project and task model | ●   |     | ●   | ●   |     |     | ●   | ●   | ●   | ●   | ●   | ●   | ●   |     |     | ●   | ●   |
| Running tasks          | ●   | ●   | ●   | ●   | ●   | ●   | ●   |     |     |     |     | ●   |     | ●   | ●   | ●   |     |
| Run events             | ●   | ●   | ●   | ●   | ●   | ●   | ●   |     |     |     |     |     |     |     | ●   |     |     |
| Hashes and the cache   | ●   |     | ●   | ●   | ●   | ●   |     |     |     |     | ●   | ●   |     |     | ●   | ●   |     |
| JSON output            | ●   |     | ●   | ●   | ●   |     | ●   | ●   | ●   | ●   | ●   | ●   |     | ●   | ●   | ●   |     |
| Editing files          | ●   |     | ●   | ●   |     |     |     | ●   |     | ●   | ●   |     |     |     |     |     |     |
| Lockfiles              |     |     |     | ●   |     |     |     |     | ●   | ●   | ●   |     |     |     |     | ●   | ●   |
| Errors and messages    | ●   | ●   | ●   | ●   | ●   | ●   | ●   | ●   | ●   | ●   | ●   | ●   |     |     | ●   | ●   |     |

## The engine

Discovery, configuration, the graph, hashing, the cache and hooks have to be joined before anything runs. `axle-cli` did that joining at first, but watch mode, the daemon and the MCP server need it too, and none of them can depend on a binary.

- A library, `axle-engine`, does that joining. It's the only crate that knows about all the others.
- `axle-cli`, `axle-daemon` and `axle-mcp` are front ends: each turns its own input into engine calls and presents the results. `axle-cli` keeps the arguments, the printing and the exit codes, and nothing else.
- The engine is a set of modules: `repository::configure` joins the projects, tags and implicit dependencies to the workspace, `compare` works out what changed and what it affects, `caching` hashes the plan and connects the cache to the run, `hooks` runs the commands before and after a run, and `watching` chooses the tasks of each run of watch mode. Each front end puts them together for its own command.
- A single `Repository` type with `load`, `reload`, `plan` and `run`, so that no front end repeats the order of a run, was planned for when watch mode arrived. It hasn't been needed: `axle watch` lives in the CLI beside `axle run`, the daemon gets its answers from the CLI ([decision 6 of watch mode](09-watch-mode.md#decisions)), and the MCP server runs `axle` for each call.
- The engine never prints. Errors come back as `Failed`, with a code, a message and a hint, and warnings as values. The front end shows them its own way: a line on the terminal, a JSON event or an editor notification.

## Loading the repository

Loading happens in a fixed order, because each step needs the one before:

1. Find the root and the package manager.
2. Read the root `axle.toml` and its presets. This gives `projects`, `plugins` and every root setting.
3. Find the projects: workspace packages, the folders under `projects`, and the projects that discovery [plugins](08-plugins.md) report.
4. Read each project's own `axle.toml`.
5. Add the tasks that plugins report, then merge the settings.
6. Link dependencies: the manifests, `implicitDependencies`, and the dependencies plugins and the import scanner find.

`axle-config` reads in two calls for this, `read_root` (step 2) and `read_projects` (step 4), since step 3 has to sit between them. `axle init` also needs to read the root alone.

## The project and task model

- The docs say **project** for anything with tasks and keep "package" for an npm package. In code a project is a `Package` in `axle-repository`.
- Where a project comes from is its `PackageKind`: `Package` for a workspace package, `Project` for a folder under `projects`, or `Plugin`, with the plugin's name beside it. The JSON `kind` has the same values: `package`, `project` and `plugin`.
- A task's command comes from a `package.json` script, a `command` in `axle.toml`, or a plugin. In `axle show`, and wherever a value's source is shown, a plugin's value sits between the defaults and the presets.
- `axle why affected`, `axle graph` and `axle boundaries` say why a dependency is there. The reason isn't stored on the edge; the engine works out where an edge came from when a command asks, as [boundaries](13-boundaries.md) describes.
- Each project has its own list of resolved dependencies, `resolved`: sorted, each a name and an opaque version string. JavaScript lockfiles fill it, and plugins fill it for `uv.lock`, `Cargo.lock` or `go.sum`. Hashing and affected only ever read that list, so a new ecosystem never touches them.

## Configuration keys

The keys the designs after [configuration](05-configuration.md) add, each section designed once so the schema grows without renames:

| Key                      | Design                                        | Meaning                                                                                                |
| ------------------------ | --------------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| `run.checkInputs`        | [configuration](05-configuration.md)          | `"off"`, `"warn"` or `"error"`                                                                         |
| `run.checkInputsWith`    | [checking inputs](19-input-check-sandbox.md)  | `"tracing"`, on Linux only, or `"sandbox"`                                                             |
| `run.ui`                 | [terminal UI](06-terminal-ui.md)              | `"stream"` or `"tui"`; `--ui` and `AXLE_UI` set it too                                                 |
| `run.logFile`            | [configuration](05-configuration.md)          | a file that also gets every task's output and the summary; `--log-file` and `AXLE_LOG_FILE` set it too |
| `[plugins.<name>]`       | [plugins](08-plugins.md)                      | `source`, `hash`, `timeout` and the plugin's own settings                                              |
| `scanImports`            | [plugins](08-plugins.md)                      | whether imports in JavaScript and TypeScript files add dependencies                                    |
| `tasks.<script>.restart` | [watch mode](09-watch-mode.md)                | for a persistent task, whether watch mode restarts it on a change                                      |
| `[watch]`                | [watch mode](09-watch-mode.md)                | `ignore`, a list of globs that never trigger a run                                                     |
| `[cache.remote]`         | [remote cache](10-remote-cache.md)            | `url`, `team`, `signature` and `encryption`; the token only ever comes from a variable                 |
| `[generators.<name>]`    | [generators](12-generators-and-migrations.md) | where a repository's own templates live                                                                |
| `[sync]`                 | [generators](12-generators-and-migrations.md) | which generated files `axle sync` keeps up to date                                                     |
| `[boundaries]`           | [boundaries](13-boundaries.md)                | `rules`, each a `tag` with an `allow` or a `deny` list, and the import checks                          |
| `[release]`              | [releases](14-releases.md)                    | `mode` (`"independent"` or `"fixed"`), `versions`, `changelog`, `hosting`, `alsoUpdate`                |

- Every section follows the rules of [configuration](05-configuration.md): it has a JSON Schema entry generated from its types, a wrong value names the file, line and column, and where a flag or a variable sets the same thing, it merges from defaults to flags.
- A key that only makes sense at the root, such as `[cache.remote]`, `[boundaries]` or `[release]`, is a mistake in a project's file, as `projects` is.
- A secret never goes in `axle.toml`. A key that needs one, such as a remote cache's token, comes from a variable.

## Running tasks

- The scheduler in `axle-run` takes a `Controls` channel rather than a flag that only says "interrupted":

```rust
pub enum Control {
    Stop,
    Restart(usize),
    Input(usize, Vec<u8>),
    Resize(Size),
}
```

- Ctrl+C sends `Stop`. The [terminal UI](06-terminal-ui.md) sends `Restart`, `Input` and `Resize`, and [watch mode](09-watch-mode.md) stops a run with `Stop` and restarts persistent tasks with `Restart`. All of them go through the same channel, so none of them needs its own path into the scheduler.
- A task runs with pipes or inside a pseudo-terminal. A pseudo-terminal is only used under the terminal UI, because it merges standard output and standard error, and plain logs must keep them apart. Nothing above the code that starts a task changes with the choice.
- Watch mode starts a new run for each change through the same code as `axle run`, with a run number on every event. The scheduler itself never loops.

## Run events

`--json` prints one event per line, and the terminal UI, the editor, reporters, watch mode and the MCP server all read those events. They're a protocol with a version, documented on the website and described by `events.schema.json` in `npm/axle`, generated from `axle-run` and checked by a test, like `axle.toml`.

- `run-started` carries `"protocol": 1`. An event gains a field without a version change, and readers ignore fields they don't know. Removing or renaming a field, or changing its meaning, raises the version.
- Every event carries `run`, a number that counts the runs of one `axle watch` session and is always `1` for `axle run`.
- Events beyond those of the [runner](02-task-graph-and-runner.md) and the [local cache](04-local-cache.md), each added by the design that first emits it:

| Event            | Design                               | Fields                                            |
| ---------------- | ------------------------------------ | ------------------------------------------------- |
| `task-skipped`   | [configuration](05-configuration.md) | `task`, `reason` (`dependency-failed`, `stopped`) |
| `input-warning`  | [configuration](05-configuration.md) | `task`, `reason`, `file`, from `--check-inputs`   |
| `task-restarted` | [terminal UI](06-terminal-ui.md)     | `task`                                            |
| `watch-change`   | [watch mode](09-watch-mode.md)       | `files`, the changed files that started a run     |
| `cache-hit`      | [remote cache](10-remote-cache.md)   | also carries `source`: `local` or `remote`        |
| `cache-stored`   | [remote cache](10-remote-cache.md)   | `task`, `hash`, `remote`                          |

- Reporter [plugins](08-plugins.md) get exactly these events, so a reporter written against the protocol also works on `axle run --json` output saved to a file.

## Hashes and the cache

- **A hash must be the same on every machine with the same files and tools.** The `node` program first counted by its path, size and modification time, which differ between CI and a laptop, so a remote cache could never hit. It counts by the version `node --version` prints, remembered per path and modification time so it isn't asked on every run. No absolute path, user name or home folder may go into a hash, and a test hashes the same fixture from two folders and compares.
- A cache entry is one `tar.zst` file named by its hash, which is also what a [remote cache](10-remote-cache.md) stores. `axle-cache` has a `Store` trait with three implementations: a shared folder, an `axle-server` and a bucket. The run loop calls the same `Cache` hook with or without one.
- Signing and encryption wrap the entry file and don't change what's inside it.
- `axle-hash` keeps the file IDs of the whole repository. Hashing incrementally from file events, with `Files::update(changed)`, waits until a measurement shows reading the IDs Git keeps is too slow for watch mode ([decision 4 of watch mode](09-watch-mode.md#decisions)).

## JSON output

The [editor extensions](07-editor-extensions.md) read `axle list --json`, `axle graph --format json`, `axle run --dry=json` and the reports of `--summarize`, and show `axle show` as it prints. The [MCP server](11-graph-explorer-and-ai-agents.md) answers with the same data.

- One model of a project, a task and an edge lives in `axle-query`. Every `--json` output, the daemon's answers and the MCP server's answers are built from it, so a field means the same thing everywhere.
- Every JSON document has `"formatVersion": 1` at the top, with the same rules as the event protocol. It isn't called `version` because the run report already uses that for the version of Axle.
- Errors in JSON carry `code`, the message page's slug. See [errors and messages](#errors-and-messages).

## Editing files

`axle init`, the editor's setup button, `axle add`, `axle generate`, `axle sync`, `axle migrate`, `axle setup agents`, `axle release` and `axle prune` all write files the user owns. They share one set of rules:

- Changes to an existing file keep its formatting, comments and key order. TOML is edited with `toml_edit`, and JSON with `jsonc-parser`'s syntax tree, through a small editor in `axle-repository` that changes values in place.
- A command that changes existing files takes `--dry-run`, which prints the changes as a diff, or for `axle release` the plan, and writes nothing: `axle init`, `axle generate`, `axle sync`, `axle migrate`, `axle setup agents` and `axle release`.
- A command writes all its files or none. It prepares every change first, then writes.

## Lockfiles

- `axle-lockfiles` reads the four JavaScript lockfiles. For [`axle prune`](15-docker-and-ci-helpers.md), `axle-prune` trims them, using that reader to find what each kept package uses, so the formats are still understood in one place. [`axle release`](14-releases.md) never edits a lockfile itself: after writing the new versions it runs the package manager to update the lockfile, except a Yarn 1 one, which holds no workspace versions.
- For other ecosystems, plugins read their own lockfiles into the project's list of resolved dependencies. Releasing there is done by those plugins, and a pruned copy takes their lockfiles as they are.

## Errors and messages

- Every error and warning has a `code`, the slug of its page under Messages, such as `unknown-implicit-dependency`. A test checks that every code has a page and every page has a code, so a new error can't ship without its page.
- The hint line in a terminal doesn't link to the page yet; the language server's diagnostics do. The codes are what a link needs.
- JSON errors and warnings, including the `warning` event, carry the code.

## Imports

[Plugins](08-plugins.md)' dependency analysis and [boundaries](13-boundaries.md)' undeclared imports both need the imports of every source file.

- The JavaScript and TypeScript scanner, `axle-imports`, is built into Axle, in Rust. Starting a plugin process for every file would be far too slow for the repositories Axle is for.
- It keeps each file's imports by its path, size and modification time, so a file that hasn't changed isn't parsed again without asking Git for file IDs first.
- Other languages' scanners are dependency-analysis plugins. Boundaries read the same results and only add the rules.

## Crates

| Crate             | What these foundations ask of it                                          |
| ----------------- | ------------------------------------------------------------------------- |
| `axle-engine`     | loads the repository, plans, hashes, caches and runs, for every front end |
| `axle-cli`        | a front end: arguments, printing and exit codes                           |
| `axle-query`      | the one JSON model of projects, tasks and edges                           |
| `axle-run`        | `Controls` for steering a run; pipes or a pseudo-terminal per task        |
| `axle-hash`       | `node` by version; no machine-specific value in a hash                    |
| `axle-config`     | `read_root` and `read_projects`; the keys above                           |
| `axle-repository` | the kind and resolved dependencies of each project; the JSON editor       |

## Decisions

1. **The joining lives in its own crate, `axle-engine`.** The other choice was to keep it in `axle-cli` and have every other front end start `axle` as a child process and read its output. That's simpler, but every answer would pay for a new process, and the front ends would depend on text meant for people. The MCP server later chose a child process for each tool call anyway, for the reasons in [its design](11-graph-explorer-and-ai-agents.md#decisions), and reads only JSON.
2. **`axle list` grows instead of a new `axle ls`.** `axle list` takes `--filter` and `--tasks`, with the same selectors as `axle run`. Two listing commands that differ only in options would confuse people.
3. **`axle-query` comes with the editor extensions.** The editor is its first user, so building it only for the graph explorer and the MCP server would have meant writing the editor's JSON twice.
4. **Hashes don't depend on the machine.** It's what makes a shared cache possible at all, and it was far cheaper to fix while only the local cache existed.
5. **Some parts need tools a contributor's machine may lack.** The JetBrains plugin needs a JDK, the Python plugin needs uv, and `axle-server`'s image needs Docker. Each is asked for only by the part that uses it, so the rest of the repository builds and tests without them.
