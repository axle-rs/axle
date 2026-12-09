# Design: editor extensions

Without an extension the editor knows nothing about Axle: you find a task's name in a `package.json`, switch to a terminal and type `axle run web#build`. The extensions for VS Code and JetBrains IDEs show every package's tasks with a run button and whether they would come from the cache, put **Run with Axle** above each script, draw the task graph, check `axle.toml` as you type, and set Axle up with one click. They only ever ask the `axle` binary, so the editor and the terminal can never disagree.

## What the user sees

### VS Code

- **The Axle sidebar** lists every package and project, and under each its tasks: the scripts in its `package.json` and the commands in its `axle.toml`. Each task has a run button and an icon saying whether it would come from the cache, run, or wait for its dependencies to know. Its description says when it last ran and how long it took, such as `cached · 3.1s, 2 h ago`. The right-click menu runs it without its dependencies, explains why it missed the cache, and shows its package's settings. The list refreshes when a `package.json` or `axle.toml` changes and after every run.
- **CodeLens** in every `package.json` Axle knows: `Run with Axle` above each script, and beside it when it last ran, or `cached` when its inputs haven't changed since.
- **Runs** are VS Code tasks, each in a terminal named after the task, such as `web#build`. Axle runs there exactly as when you type the command: the terminal UI when the run has several tasks, labelled lines for one, colours, and typing into interactive tasks. Ctrl+C stops it as usual. A status bar item shows the last run, such as `$(check) 12 tasks, 9 cached, saved 41s`, or the task that failed, and clicking it opens that run's report. Axle tasks also appear in **Tasks: Run Task** and can be saved in `tasks.json`.
- **The task graph** opens in a panel with **Axle: Show Task Graph**: the tasks of the chosen task names in columns, each after what it waits for. Clicking a task opens where it is defined; its run button runs it.
- **Axle: Generate…** opens a form built from `axle generate --json`, which lists every generator with its variables, their prompts, choices, defaults and patterns, whether it takes a folder, and the frameworks `app` and `package` can start from. Values are checked as they're typed. **Preview** runs the generator with `--dry-run --json` and shows each file as a diff; **Generate** runs it for real. The JetBrains plugin has the same form as a dialog.
- **Axle: Show Settings** shows `axle show` for the package or project of the file you're in, as a read-only document.
- **`axle.toml`** gets completion, hover text and errors as you type, and go-to-definition from a task name such as `^build` or `web#build` to its script or command. This comes from the language server described below.
- **Setting up:** in a repository with a `package.json` but no Axle, the sidebar shows **Set Up Axle**. It runs `axle init` and then installs the dependency it added. If Axle isn't installed yet, it runs `axle init` through the package manager's one-off runner (`pnpm dlx`, `npx`, `yarn dlx` or `bunx`).

### JetBrains IDEs

The plugin offers the same in IntelliJ IDEA, WebStorm and the other JetBrains IDEs:

- an **Axle tool window** with the same tree, run buttons and cache icons;
- **gutter icons** beside each script in `package.json`, the JetBrains counterpart of CodeLens;
- runs in the **Run tool window**, through an Axle run configuration that can also be saved and shared;
- the task graph in a tool window tab;
- `axle.toml` support through the same language server;
- a **Set Up Axle** notification in a repository without Axle.

### Which Axle the editor uses

The `axle.path` setting if it is set, otherwise `AXLE_BINARY`, otherwise the binary of the `@axle-rs/axle` package the repository installs, otherwise `axle` on the `PATH`. That is the order the `@axle-rs/axle` launcher itself follows, so a repository's scripts and its editor pick the same binary. So the editor runs the same version as the repository's scripts and CI. If there is none, the sidebar offers to set Axle up. If the binary prints a `formatVersion` the extension doesn't know, it says to update the extension.

## Rules

- **The extensions never reimplement Axle.** They run `axle` commands and read their JSON: what the packages and tasks are, what a task waits for, what would come from the cache and where a task is defined. They read `package.json` and `axle.toml` only through the language server and Axle's own answers.
- **Every JSON the editor reads is built from `axle-query`**, the one model of projects and tasks, and of what each task waits for, in [foundations](foundations.md#json-output). A field means the same in `axle list`, `axle graph`, a dry run and the [MCP server](11-graph-explorer-and-ai-agents.md).
- **The editor never blocks.** Every `axle` call runs in the background, one at a time per kind, and a newer request cancels an older one. A failed call shows Axle's message and a link to its message page, using the error's `code`.
- **Runs are plain `axle run` commands.** The extension starts `axle run <task> --summarize` as a VS Code task and reads the report it writes when the run ends. The output, the result and the exit code are the same as typing the command.
- **One language server for every editor.** It is `axle lsp`, part of the binary, so `axle.toml` is checked by the same code that reads it for a run. VS Code and JetBrains start it; other editors such as Neovim, Helix or Zed can too.

## What the editor reads

- **`axle list --json`:** each package has `tasks`, one per script or configured command, with `name`, `command`, `persistent`, `interactive`, `cache` and `definedAt`: the file and line it comes from, such as `{ "file": "packages/web/package.json", "line": 7 }`, or `null` when no file sets its command. `scripts` is there too, for tools that only want the names.
- **`axle graph <tasks> --format json`:** a format giving `tasks`, each with its name, package, script, variant, folder, `persistent` and `waitsFor`, the tasks it waits for: the same fields a dry run gives, which adds what each would run and its cache status.
- **`axle run <tasks> --dry=json`:** each task has `lastRun`: when this checkout last stored or restored it from the cache, as `at` in milliseconds since 1970, with its `durationMs` and `hash`, or `null`. Comparing that hash with the task's `hash` tells whether it is still current.
- **The run report** that `--summarize` writes to `.axle/runs/`: each task's status and time, and `savedMs`, the time the cache saved. The extension watches the folder, so a run typed in any terminal with `--summarize` updates the status bar and sidebar too.

The sidebar asks `axle list --json` for the tree, then `axle run <every task name> --dry=json` for the cache icons and last runs. The second can take longer in a big repository, so the tree shows first.

Each window also starts `axle daemon`, the [daemon of watch mode](09-watch-mode.md#the-daemon), which keeps the repository loaded, answers both questions with the same JSON and says when files change, so the tree and the cache icons update as you save. When it can't start, the extension runs `axle` for each refresh as described above.

## The language server

`axle lsp` speaks the [Language Server Protocol](https://microsoft.github.io/language-server-protocol/) over standard input and output, for every `axle.toml` in the repository:

- **Errors and warnings** as you type, from reading the unsaved text the way a run would, each with its code and a link to its message page.
- **Completion** of keys and values from the same model the JSON Schema is generated from, task names in `dependsOn` and `with`, and package names in `implicitDependencies`. A package's `axle.toml` is only offered the keys it can have.
- **Hover** shows a key's description from the schema, and for a task reference, what it runs.
- **Go to definition** from a task reference or a `[tasks.<name>]` table to its script or command, from a package in `implicitDependencies` to its `package.json`, and from a preset in `extends` to its file.

It answers only for files named `axle.toml`, so an editor can start it for every TOML file.

## Code

- **`axle-query`:** `Repository`, `Project` and `Task` with its `Location`, built from a `Workspace` and `Config`; `Planned`, a task of a run with what it waits for, built from a `Plan`; and `Rehearsed`, a planned task with its command, hash, cache status and `LastRun`. `serde` names are in camelCase. `axle list`, `axle graph` and the dry run print them.
- **`axle-config`:** reading one file from text instead of disk, for the language server, giving the same errors with their lines; the line of each script in `package.json` comes from the JSON reader in `axle-repository`, which knows the line of every value.
- **`axle-cache`:** `last_ran` gives when this checkout last stored or restored a task, from the time its record was written, with the entry's duration and hash, for `lastRun`.
- **`axle-lsp`:** the server, on [`lsp-server`](https://crates.io/crates/lsp-server) and [`lsp-types`](https://crates.io/crates/lsp-types), with one thread reading messages and the repository loaded once, then again when a file changes.
- **`axle-cli`:** `axle lsp`, `--format json` for `axle graph`, and the fields above.
- **`editors/vscode`:** `axle.ts` finds the binary and runs it, `tasks.ts` the sidebar, `lenses.ts` the CodeLens, `runs.ts` the task provider, the reports and the status bar, `graph.ts` the panel, `layout.ts` and `page.ts` its layout and drawing, `setup.ts` the setup button, `daemon.ts` the connection to `axle daemon`, and `language.ts` the client for `axle lsp` through [`vscode-languageclient`](https://www.npmjs.com/package/vscode-languageclient). The parts that don't need VS Code, such as summing up a report, laying out the graph, saying how long ago something happened and finding a file's package, are plain functions with their own tests.
- **`editors/jetbrains`:** a Kotlin plugin built with Gradle and the IntelliJ Platform Gradle Plugin, for IntelliJ Platform 2026.3 and later. `AxleState` runs `axle` in the background and tells the rest when it changes; `TasksWindow.kt` is the tool window, `Runs.kt` the run configuration, `Scripts.kt` the gutter icons, `GraphPanel.kt` the graph tab, `LanguageServer.kt` starts `axle lsp` through the platform's LSP support, and `Onboarding.kt` the setup. As in VS Code, the parts that don't need the IDE, in `Model.kt`, `Describe.kt`, `Layout.kt`, `Places.kt`, `Setup.kt` and `Locate.kt`, are plain functions with their own tests.

## Tests

- **Model:** `axle-query` unit tests, and CLI tests of each JSON output against the fixtures, including `definedAt` lines and `lastRun` after a run.
- **Language server:** tests in `crates/axle-lsp/tests` drive the server through an in-memory connection: errors for a broken file, completion of keys, task names and packages, hover and go-to-definition.
- **VS Code:** `vitest` for the plain functions; an integration test starts VS Code with the extension on a fixture repository, checks the sidebar, CodeLens and task provider, runs a task and checks the status bar and the task's cache icon, then edits `axle.toml` and checks the errors and completion that come from `axle lsp`.
- **JetBrains:** JUnit tests for the plain functions, and the IntelliJ Platform's test framework, run by Gradle, for the tree, the gutter icons and the run configuration, on a copy of a fixture with the real `axle`.
- **Same answers:** a test reads the fixtures through the extension's parsing of real `axle` output, so a change to the JSON that breaks the editor fails in this repository.

## Out of scope

- Debugging a task from the editor.
- The interactive [graph explorer](11-graph-explorer-and-ai-agents.md), which is `axle graph --web` in the browser. The panel here shows the graph of a run.
- Workspaces with several folders: the extension reads the first one, which is where a monorepo's root usually is.
- Extensions for other editors. They can use `axle lsp`, and the website says how.

## Decisions

1. **Read Axle through its JSON commands**, rather than a library or a server of its own. The editor then runs exactly what the terminal runs, at the version the repository installs. The cost is starting a process per question, which takes milliseconds, and the [daemon](09-watch-mode.md#the-daemon) removes it.
2. **Run tasks as VS Code tasks of `axle run --summarize`, and read the report when the run ends.** Drawing runs from `--json` events in a terminal the extension controls would mean copying how Axle prints a run into TypeScript, and again into Kotlin for JetBrains, and interactive tasks would need their own terminal. A real terminal shows Axle as it is, including the terminal UI, and the report gives the status bar and sidebar what they need. The cost is a report file per run in `.axle/runs/`, which is ignored by Git.
3. **"When it last ran" comes from the cache's record for this checkout:** when the checkout last stored or restored the task, and how long the task took. That needs no new file, and it is what matters for the next run. A run that failed isn't remembered after the editor closes, since failures aren't cached.
4. **The language server is `axle lsp`, in Rust, inside the `axle` binary.** It checks `axle.toml` with the same code a run uses, every editor gets the same answers, and there is nothing extra to install. `lsp-server` and `lsp-types` are the crates `rust-analyzer` is built on; they are synchronous, so the server needs no async runtime.
5. **The graph panel lays tasks out itself**, each in the column after the longest chain of tasks it waits for, and draws them with plain HTML and SVG. A task graph is already in run order, so this layout reads well, and the panel loads no graph library. The full explorer is [`axle graph --web`](11-graph-explorer-and-ai-agents.md).
6. **Setting up runs `axle init`, through the package manager's one-off runner when Axle isn't installed,** so one click works in a repository that has never seen Axle.
7. **The JetBrains plugin is written in Kotlin and built with Gradle and the IntelliJ Platform Gradle Plugin**, the tools JetBrains supports. Building it needs JDK 25, which `CONTRIBUTING.md` lists; the rest of the repository doesn't, so `pnpm build` and `pnpm test` leave the plugin to Gradle and its own CI job. Runs go to the Run tool window rather than a terminal, so Axle prints labelled lines there instead of its terminal UI.
8. **The VS Code integration test uses `@vscode/test-electron`,** which downloads a copy of VS Code the first time and keeps it in `.vscode-test`, or uses an installed one named by `VSCODE_EXECUTABLE`. It runs in its own CI job under `xvfb-run`, since it opens a window.
