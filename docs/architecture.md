# Architecture

Axle is a Rust workspace that produces two binaries, the `axle` command and `axle-server`, the self-hostable remote cache server, plus a VS Code extension, a JetBrains plugin and an npm package that delivers `axle`. The TypeScript and Kotlin sides only present what the Rust side does.

## How a run works

1. **Discover the workspace:** read `pnpm-workspace.yaml` or the `workspaces` in `package.json`, the projects listed in `axle.toml`, and the projects plugins find, to know every package and project and its tasks.
2. **Build the task graph:** a package's `build` waits for the `build` of every package it depends on. With `--affected`, only the packages a change touches, found by asking Git and reading the lockfile, are selected.
3. **Hash the inputs:** source files, the lockfile entries a task uses, its environment variables, its command and the hashes of the tasks it depends on.
4. **Check the cache:** restore the saved outputs and log if that hash has been seen before.
5. **Run what's left**, as many tasks at once as there are CPU cores.
6. **Save the results** locally and, optionally, in a shared cache.

## Crates

Each crate has one job.

| Crate                  | Kind    | Responsibility                                                                                                                                                                                    |
| ---------------------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `axle-benchmarks`      | library | Checks Axle's speed budgets on generated repositories, in a release build, so a change that makes Axle slower fails CI                                                                            |
| `axle-boundaries`      | library | Checks which projects may depend on which, using tags, and catches imports of packages a project does not declare, for `axle boundaries`                                                          |
| `axle-cache`           | library | Stores and restores task outputs and logs, locally and in a remote cache: a shared folder, an S3 bucket, an Azure container or an `axle-server`, with signed and encrypted entries                |
| `axle-cli`             | binary  | The `axle` command: reads the arguments and prints the results. Everything else lives in the other crates                                                                                         |
| `axle-config`          | library | Reads, merges and checks `axle.toml` files                                                                                                                                                        |
| `axle-daemon`          | library | The server behind `axle daemon`, which keeps the repository loaded for an editor and tells it when files change                                                                                   |
| `axle-engine`          | library | Loads the repository, works out what changed, hashes and caches tasks, runs hooks and edits files, for every front end: the command, the daemon and the MCP server                                |
| `axle-filewatch`       | library | Watches the repository's files and reports changes, leaving out what Git ignores, for `axle watch` and `axle daemon`                                                                              |
| `axle-frameworks`      | library | Recognises frameworks from a package's dependencies and the environment variables they build into the code                                                                                        |
| `axle-generate`        | library | Creates packages and files from templates for `axle generate`                                                                                                                                     |
| `axle-globwalk`        | library | Walks a repository on all CPU cores and finds the folders that match workspace patterns such as `apps/*`, respecting `.gitignore`, and matches paths against glob patterns                        |
| `axle-hash`            | library | Hashes each task's inputs into the key its cached result is stored under                                                                                                                          |
| `axle-imports`         | library | Finds the imports of JavaScript and TypeScript files, so Axle can tell which packages depend on which from the source and which test files a change reaches                                       |
| `axle-lockfiles`       | library | Reads pnpm, aube, nub, npm, Yarn and Bun lockfiles and works out which resolved dependencies each workspace package uses                                                                          |
| `axle-lsp`             | library | The language server for `axle.toml` behind `axle lsp`: errors as you type, completion, hover and go-to-definition in editors                                                                      |
| `axle-mcp`             | library | An MCP server, so AI coding agents can ask Axle about the repository and run its tasks                                                                                                            |
| `axle-migrate`         | library | Rewrites settings written for an earlier Axle version, keeping their formatting, for `axle migrate`                                                                                               |
| `axle-package-manager` | library | Works out which package manager a JavaScript monorepo uses: npm, pnpm, Yarn, Bun, nub or aube                                                                                                     |
| `axle-paths`           | library | Repository-relative paths that use `/` as the separator on every system, and the folders every walk skips                                                                                         |
| `axle-plugin`          | library | Runs plugins: separate programs, written in any language, that Axle starts and talks to in JSON                                                                                                   |
| `axle-profile`         | library | Writes a timeline of a run, which task ran when and for how long, for browser performance viewers                                                                                                 |
| `axle-proxy`           | library | Serves several dev servers on one local address for `[proxy]`, sending each request, WebSocket upgrades included, to a dev server by its path                                                     |
| `axle-prune`           | library | Trims a lockfile to the packages `axle prune` keeps, for pnpm, npm, Yarn, Bun, nub and aube                                                                                                       |
| `axle-query`           | library | Answers questions about the repository's packages, tasks and graph for the editor, `axle list`, `axle graph` and the MCP server                                                                   |
| `axle-release`         | library | Works out versions and changelogs for `axle release`                                                                                                                                              |
| `axle-repository`      | library | Finds a repository's root, its package manager and its packages and projects, with their scripts and what they depend on                                                                          |
| `axle-run`             | library | Runs tasks in parallel, in dependency order, through the package manager, and reports what happens as events                                                                                      |
| `axle-scm`             | library | Reads Git to find which files changed between two references                                                                                                                                      |
| `axle-server`          | binary  | A self-hostable remote cache server, so a team and CI can share task results, storing entries in a folder or an S3 bucket                                                                         |
| `axle-task-access`     | library | Notices inputs a task doesn't declare: on Linux by following the files it reads, elsewhere by running it again in a copy of the repository holding only its inputs                                |
| `axle-task-graph`      | library | Builds the task graph from the packages and their dependencies, selects packages with filters, works out which packages and tasks a change affects, and checks for tasks that wait for each other |
| `axle-test-utils`      | library | Helpers shared by Axle's Rust tests, such as creating a temporary monorepo                                                                                                                        |
| `axle-ui`              | library | Axle's terminal output: colours, error and warning messages, the labelled output of a run, and the terminal UI                                                                                    |

The binaries depend on the libraries, never the other way round.

## Around the engine

| Folder                   | What it is                                                                                                                                                                                                                                                                                 |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `editors/vscode`         | The VS Code extension. It calls `axle` rather than reimplementing it.                                                                                                                                                                                                                      |
| `editors/jetbrains`      | The JetBrains plugin, for IntelliJ IDEA, WebStorm and the other JetBrains IDEs, in Kotlin and built with Gradle. Like the extension, it calls `axle`.                                                                                                                                      |
| `npm/axle`               | `@axle-rs/axle`, which finds the prebuilt binary for the user's system and runs it. See [distribution](distribution.md).                                                                                                                                                                   |
| `npm/plugin`             | `@axle-rs/plugin`, the TypeScript kit for writing plugins: `definePlugin`, the types of the protocol, `start` for tests and helpers for tasks of JavaScript tools.                                                                                                                         |
| `npm/create-axle-plugin` | `create-axle-plugin`, which starts a new plugin from the template in `template/`, with tests and a release workflow.                                                                                                                                                                       |
| `plugins`                | The official plugins, one folder each, in the language of their ecosystem, `plugins/java-shared`, the code the Gradle and Maven plugins share, `official.json`, the released ones, and `plugins/community`, the list of community plugins.                                                 |
| `plugins/owners`         | The owners plugin, in TypeScript with the kit: writes `CODEOWNERS` for GitHub, GitLab or Bitbucket through `sync`, from owners by project, folder and tag.                                                                                                                                 |
| `plugins/conformance`    | The conformance plugin, in TypeScript with the kit: rules every project follows, such as a README, a license and required scripts, checked through `check`.                                                                                                                                |
| `graph`                  | The browser app behind `axle graph --web`: TypeScript and CSS, whose types `axle-cli`'s build script strips with oxc before it embeds them into one HTML page, with the shared `website/src/styles/tokens.css`.                                                                            |
| `inspector`              | The page `axle run --summarize` writes beside its report: a timeline and the details of each task, in TypeScript and CSS, embedded the same way.                                                                                                                                           |
| `form`                   | The Generate form `axle generate --html` prints and the editors show: every generator with its variables, a live preview of the files and the command, in TypeScript and CSS, embedded the same way. The editor that shows it answers its requests.                                        |
| `npm/create-axle`        | `create-axle`, behind `pnpm create axle` and its npm, Yarn, Bun, nub and aube equivalents, which runs `axle create` to create a new monorepo from a template in the `axle-rs/axle-templates` repository.                                                                                   |
| `tests/fixtures`         | Sample monorepos shared by the Rust tests, each with the `expected.json` that `axle list --json` must print. See [testing](testing.md).                                                                                                                                                    |
| `scripts`                | Helper scripts behind `pnpm clean`, `pnpm bootstrap`, `pnpm vscode`, packaging, releases and the editor icons, with their tests.                                                                                                                                                           |
| `benchmarks`             | `axle-comparison`, which times Axle and other monorepo build tools on generated monorepos, checks each did the work it should, and saves the results as JSON.                                                                                                                              |
| `website`                | The axlers.dev website, built with Astro and Starlight: the landing page and the user docs under `/docs/`. Its logo, `src/assets/logo.svg`, is the source of every Axle icon and sits beside the name in the site header, and `src/assets/wordmark.svg` puts them together for the README. |
| `docs/design`            | The design behind each part of Axle, with the decisions it settled, and [foundations](design/foundations.md), the shapes they share.                                                                                                                                                       |

## Two kinds of docs

- **The website** (`website/src/content/docs/`) is for people using Axle, in sections: getting started, core concepts, crafting your repository, moving to Axle, official plugins, extending Axle, messages (one page per error and warning) and reference (a page per command and for the settings), then pages on the community, the support policy and telemetry. Each page is a Markdown or MDX file, and pull requests that change behaviour update the matching page.
- **The `docs/` folder** is for people working on Axle: architecture, testing, distribution, and the designs in `docs/design/` with the foundations they share.

## Principles

- A cache hit must never produce a different result from running the task.
- The work Axle does should depend on how much changed, not on the size of the repository.
- `axle.toml` only ever adds to what Axle finds by itself.
- pnpm, npm, Yarn, Bun, nub and aube work the same, on Windows, macOS and Linux.
- Speed is measured: each [speed budget](testing.md#speed-budgets) has a test.
- Every error says what is wrong and how to fix it.
- Axle collects no telemetry.
- Every breaking change to `axle.toml` comes with a migration in `axle migrate`.
- `unsafe` is forbidden across the workspace.
