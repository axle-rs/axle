# Design: plugins

Axle knows JavaScript workspaces and the projects listed in `axle.toml`. Plugins let anyone teach it another ecosystem, in the language they already use: a plugin finds projects and their dependencies, adds tasks from files a project already has, finds dependencies in the source code, turns a run into other formats, and runs hooks. The first one is the Python plugin, which makes a repository of JavaScript and Python packages build in one correct, cached run.

## What the user sees

A repository lists the plugins it uses in its root `axle.toml`:

```toml
[plugins.python]
source = "npm:@axle-rs/plugin-python@1.0.0"
hash = "sha256-9f2c…"

[plugins.reports]
source = "./tools/axle-reports"
format = "junit"
```

- `source` says where the plugin comes from: a folder in the repository, an npm package, or a URL of a `.tar.gz`. `hash` is the SHA-256 of what was downloaded; a folder in the repository needs none, since Git already tracks it. Every other key is the plugin's own setting and is passed to it.
- `axle add python` looks the plugin up, downloads it, and writes its `[plugins.python]` with the version and hash in one step. `axle add ./tools/axle-reports` adds a folder. `axle plugins` lists the official plugins and those in the community list, and which the repository uses.
- Then everything works as it does for packages. `axle list` shows the Python packages beside the JavaScript ones with `kind` `plugin`; `axle run build` builds both in dependency order; `axle show` says a setting came from a plugin; the cache, `--affected` and the editor treat the new projects like any other.
- When a plugin is missing, has the wrong hash, crashes, hangs or answers nonsense, Axle names the plugin and what went wrong, each with its own page under Messages. Commands that only read the repository carry on without that plugin, with the warning `plugin-skipped`; commands whose answer would be wrong without it stop. A plugin never hangs Axle: every question has a time limit.
- `axle sync` writes the files plugins that can `sync` want, such as a `CODEOWNERS`, and `axle boundaries` reports the rules plugins that can `check` find broken, beside its own.

### Writing a plugin

A plugin is a folder with an `axle-plugin.toml` and a program:

```toml
name = "reports"
protocol = 1
command = ["node", "index.js"]
```

`command` runs in the plugin's folder. A plugin that only ships [generators](12-generators-and-migrations.md) names their folder with `generators` and leaves `command` out; Axle never starts it. Axle starts it when it needs an answer and talks to it in JSON over standard input and output. `@axle-rs/plugin` does the talking for TypeScript plugins, and `pnpm create axle-plugin` starts one with tests and a release workflow. The protocol is documented on the website, so a plugin can be written in any language.

## The protocol

Messages are [JSON-RPC 2.0](https://www.jsonrpc.org/specification), one per line, the way language servers talk but without their headers. Axle sends requests, the plugin answers each, and either side may send notifications. A plugin writes anything else to standard error, which Axle shows when the plugin fails.

1. **`initialize`** `{ protocol, axle, root, settings }` → `{ protocol, capabilities, watch }`. `capabilities` lists what the plugin does: `discover`, `tasks`, `dependencies`, `report`, `hooks` and `batch`, `migrate`, `publish` and `upgrade`, which [migrations](12-generators-and-migrations.md) and [releases](14-releases.md) add, and `sync` and `check`. `watch` is a list of globs, relative to the root, of the files the plugin's answers depend on, such as `**/pyproject.toml` and `uv.lock`.
2. **`discover`** `{ projects }` → `{ projects: [{ name, folder, dependencies, lockfile }], lockfiles }`. `projects` are the ones Axle already knows, so a plugin can refer to them. `lockfile` lists each resolved dependency as `{ name, version }`, which Axle hashes like a JavaScript lockfile. `lockfiles` names the files those versions came from, which Axle leaves out of every task's inputs and counts against the plugin's projects for `--affected`.
3. **`tasks`** `{ projects }` → `{ tasks: [{ project, name, command, settings }] }`. `settings` takes the keys of `[tasks.<name>]`, such as `outputs`, `inputs`, `dependsOn`, `persistent` and `cache`; anything a repository's own `axle.toml` sets wins.
4. **`dependencies`** `{ projects }` → `{ dependencies: [{ from, to }] }`.
5. **`report`**: Axle sends each run event as an `event` notification, exactly as `axle run --json` prints it, then the request `finish` `{}` → `{ files }`, the files the plugin wrote.
6. **`hooks`**: `before` `{ tasks }` and `after` `{ tasks, results }`, each answered when the hook is done.
7. **`batch`**: `run` `{ tasks: [{ task, project, folder, command, arguments, env }] }` → `{ results: [{ task, exitCode }] }`, with an `output` notification `{ task, stream, line }` from the plugin for each line a task prints. See [batch mode](#batch-mode).
8. **`sync`** `{ projects: [{ name, folder, kind, tags, dependencies }] }` → `{ files: [{ path, contents }] }`, during `axle sync`.
9. **`check`** `{ projects }`, the projects `axle boundaries` checks, → `{ violations: [{ rule, message, project, file, line, severity, hint }] }`; all but `rule` and `message` are optional, and `severity` is `error` or `warning`.
10. **`upgrade`** `{ projects }`, as `sync` sends them, → `{ files: [{ path, contents }], changes }`, during `axle migrate --upgrade`: the files that move projects to the version of the plugin's tool it supports, and a line for each change.
11. **`shutdown`**, then the plugin exits.

The protocol has its own version. A plugin answers `initialize` with the version it speaks; Axle refuses a version it doesn't know with a message to update Axle or the plugin. Fields are added without a new version and readers ignore fields they don't know, the rules of the [run events](foundations.md#run-events).

## Rules

- **A plugin's answers are cached.** Starting a process for every `axle run` would make every command slower. Axle keeps each plugin's answers to `discover`, `tasks` and `dependencies` in `.axle/plugins/<name>.json` with a hash of its `watch` files, its settings and its own files, and asks again only when that hash changes. So a plugin costs nothing until a file it reads changes.
- **Every request has a time limit**: 30 seconds, or `timeout` in the plugin's settings. When it passes, or the plugin exits or writes something that isn't the answer, Axle kills it with a message that names the plugin and shows the end of its standard error.
- **A broken plugin stops only what it would make wrong.** While Axle reads the repository, a plugin that fails in any of those ways, or whose projects clash with another's, is left out of commands that only read: `axle list`, `axle graph`, `axle show`, `axle cache`, `axle remote`, `axle daemon` and `axle lsp`, and through them the editors and the MCP server's tools that read. They print `plugin-skipped`, naming the plugin and the error, and the language server shows it on the plugin's table in the root `axle.toml`. Every other command stops with the error, as does `--affected` with any command. The daemon's preview of a run leaves the plugin out too, where `axle run --dry` would stop: it only feeds the editor's task list.
- **Synced files and checked rules are held to the same standard as generators.** A path a plugin wants written can't leave the repository, go into `.git`, or have a name Windows can't use; two that want the same file, a plugin or `typescriptReferences`, stop `axle sync` before it writes anything. The files of `upgrade` are checked the same way, and two plugins that upgrade the same file stop `axle migrate --upgrade`. A violation's `project` must be one Axle sent and its `file` inside the repository.
- **Plugins run with the user's permissions**, so Axle only runs the ones listed in the root `axle.toml`. A downloaded plugin is checked against its `hash` before it is unpacked, and kept in the global cache folder by hash, so it is downloaded once per machine.
- **Plugins never change what Axle knows on their own authority.** A project a plugin reports can't take the name or folder of a workspace package or another plugin's project, and its tasks can't override what the repository's `axle.toml` sets.
- **Loading stays in the order of [foundations](foundations.md#loading-the-repository):** read the root `axle.toml`, find the workspace packages and configured projects, ask the discovery plugins, read every project's `axle.toml`, add the plugins' tasks, merge the settings, then link the dependencies, including those the plugins found.

## Batch mode

Some tools run much faster once for many projects than once per project: a test runner that starts slowly, a compiler with a warm cache. A plugin that can `batch` marks the tasks it can run together with `batch = true` in their settings. During `axle run`, the tasks of one plugin that are ready to start at the same moment become one batch:

- Axle checks each task's cache as usual. The tasks that come from the cache are done; the rest go to the plugin in one `run` request, with the command, arguments and `setEnv` of each.
- The plugin runs them however it likes and sends each line of output as an `output` notification naming the task, then answers with each task's exit code. Axle shows, caches and reports each task on its own, exactly as if it had run alone.
- A batch takes one of the run's slots, and Axle starts the plugin the first time it needs it and keeps it for the rest of the run, starting another when two batches run at once. `run` has no time limit, since tasks take as long as they take; stopping the run stops the plugin, and its tasks count as stopped.
- A task is only batched while its command is still the plugin's. When the repository's `axle.toml` gives it another `command`, or sets `batch = false`, or makes it persistent, interactive or exclusive, it runs on its own like any task.
- If the plugin fails, every task of the batch fails with the plugin's message in its output.

The cost is that the tasks of a batch see the plugin's environment rather than their own, apart from `setEnv`. Strict environment variables still decide their hashes.

## Code

- **`axle-plugin`:** the manifest, starting a plugin, the JSON-RPC connection with its time limits, the cache of answers, and downloading and checking a plugin.
- **`axle-config`:** `[plugins.<name>]` with `source`, `hash`, `timeout` and free settings, in the schema.
- **`axle-repository`:** a project's `kind` can be `plugin`, and its `lockfile` holds the resolved dependencies a plugin reports.
- **`axle-engine`:** loading in the order above, and the hooks and reporters during a run.
- **`axle-imports`:** the JavaScript and TypeScript import scanner, with `scanImports` in `axle.toml` to turn it on.
- **`axle-cli`:** `axle add` and `axle plugins`, and for each command whether it needs every plugin or carries on without a broken one.
- **`axle-boundaries`:** a problem's `severity`, and `plugin-rule-broken` with the plugin and rule.
- **`axle-lsp`:** the `plugin-skipped` warning on the plugin's table in the root `axle.toml`.
- **`axle-run`:** a `Batcher` runs the ready tasks of one plugin together in one slot, each still checked, cached and reported on its own.
- **`npm/plugin`:** `@axle-rs/plugin`, the TypeScript kit: `definePlugin({ discover, tasks, dependencies, report, hooks, batch, migrate, publish, sync, check })` and the types of every message.
- **`plugins/owners`** and **`plugins/conformance`:** the official plugins built on `sync` and `check`, in TypeScript with the kit.
- **`npm/create-axle-plugin`:** the starter.
- **`plugins/python`:** the Python plugin, in Python, run with `uv`.
- **`plugins/cargo`, `plugins/go`, `plugins/dotnet`, `plugins/gradle`, `plugins/maven`:** the plugins for Rust, Go, .NET and the JVM, each in its ecosystem's language; see [their design](21-ecosystem-plugins.md).
- **`plugins/community`:** `plugins.json`, the community list `axle plugins` reads.

## Tests

- **Host:** example plugins in Node.js under `tests/fixtures/plugins` for each kind, plus one that crashes, one that hangs, one that prints nonsense and one that speaks a newer protocol; tests that each fails with its message and never hangs Axle.
- **Downloads:** a plugin served from a local folder with the right hash, then with a wrong one, which is refused before anything runs.
- **Cache:** a second `axle list` doesn't start the plugin, and one after a watched file changes does.
- **Kit and starter:** Vitest tests, and the starter's own tests run in CI.
- **Python:** the plugin's tests with `pytest`, and the mixed fixture built twice, the second time all from the cache.
- **A broken plugin:** `axle list`, `graph`, `show` and `cache status` carry on with the warning while `run`, `watch`, `affected`, `--affected`, `boundaries`, `sync`, `prune` and `release` stop; the daemon answers `list` and stays up; the language server warns on the plugin's table and still completes task names.
- **Sync and check:** a fixture plugin that can do both: `axle sync --check`, `--dry-run` and writing, paths outside the repository or in `.git`, a clash with `typescriptReferences`, violations as errors and warnings in text and JSON, `--filter`, and a violation for a project Axle doesn't know.
- **Owners and conformance:** unit tests with the kit's testing helper, and end-to-end tests that run the real `axle` on a repository.

## Out of scope

- The designs of the official plugins: [JavaScript tool plugins](17-javascript-tool-plugins.md), for Vite, Vitest, Jest, Playwright, ESLint and Docker, and [ecosystem plugins](21-ecosystem-plugins.md), for Cargo, Go, .NET, Gradle and Maven.
- Running plugins in a sandbox. They are programs the repository chose, like its scripts.

## Decisions

1. **JSON-RPC 2.0, one message per line,** rather than a protocol of Axle's own or language-server framing. Every language has a JSON reader, line framing needs no parser, and the request and response shapes are already known to anyone who has written for an editor.
2. **A plugin is a folder with `axle-plugin.toml` and any command,** so a plugin can be a Node script, a Python program run by `uv`, or a compiled binary, and Axle needs to know nothing about its language.
3. **Answers are cached by the hash of the files the plugin says it reads,** so plugins don't slow down every command. The cost is that a plugin must list its files; one that reads a file it doesn't list gives stale answers until something it does list changes, and its guide says so.
4. **Sources are a folder, an npm package or a URL, each with a SHA-256 hash** except the folder. npm is where most plugins will live and needs no account to install from; a URL covers plugins released elsewhere, such as GitHub releases.
5. **The Python plugin is written in Python and run with `uv`:** Python developers can read and improve it, and every repository it serves already has `uv`. Building and testing it needs Python and `uv`, on a contributor's machine and in CI.
6. **Batch mode is a capability of its own,** since it changes how tasks run rather than what Axle knows, and every other part works without it.
7. **A batch is the tasks of one plugin that are ready at the same moment,** rather than every task the plugin could run. Waiting to gather more would hold back tasks that could start, and dependencies already decide what can run together. A batch takes one slot, since the plugin decides how much it runs at once.
8. **Commands that only read carry on without a broken plugin; the rest stop.** One plugin that can't start on one computer shouldn't take the editor's sidebar, the language server and `axle list` down with it, and those show what's left with a warning that names the plugin. But a command that decides what runs, what changed, what's released or what passes would give an answer that looks right and isn't: `axle run` and `axle watch` would skip the plugin's projects, `axle affected` and `--affected` could leave out a project CI must test, `axle boundaries` and `axle sync --check` could pass a repository that breaks a rule or holds a stale file, `axle prune` would leave projects out of the copy, and `axle release` could miss a package. `axle generate` places a new project beside the others and could take a name or folder the plugin's project has, and `axle why miss` explains hashes that the plugin's lockfile versions change, so both stop too. A plugin is left out of a read-only command whatever went wrong, a wrong hash included: it isn't run either way.
9. **`sync` and `check` are capabilities, not a protocol version.** Capabilities are negotiated in `initialize` and Axle asks a plugin only what it says it can do, so an older plugin is never asked and an older Axle never asks: protocol 1 stays.
10. **Plugins' rules run in `axle boundaries`, not a new `axle check`.** `axle boundaries` is already the command CI runs to check a repository's shape, with `--filter`, `--affected`, `--json` and the exit code a check needs; a plugin's rule is another problem in the same list, with a `severity`. A second command would split one job in two and make every CI configuration run both. The cost is a name that says less than it does; the reference page lists both kinds of rule.
11. **`sync` and `check` get each project's kind, tags and dependencies,** not only its name and folder as `discover` does. Tags are how a repository groups projects, so plugins such as owners and conformance can say "projects tagged `team:billing`" without reading every `axle.toml` themselves. Settings of a project's own `axle.toml` aren't sent: a plugin's settings live under `[plugins.<name>]`.
12. **A plugin's synced files and violations aren't cached,** unlike its projects and tasks: `axle sync` and `axle boundaries` run when someone asks, and a plugin decides from files it may not list in `watch`.
