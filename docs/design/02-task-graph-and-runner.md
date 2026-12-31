# Design: task graph and runner

Axle runs a script in every package that has it, in the right order and as many at once as the machine allows. It builds on the packages and dependencies from [workspace discovery](01-workspace-discovery.md).

## What the user sees

```sh
axle run build
```

```
Running build in 3 packages with pnpm, up to 16 tasks at once.

@acme/core#build  > tsc -p .
@acme/ui#build    > vite build
@acme/ui#build    built in 812ms
@acme/web#build   > next build

✓ 3 tasks passed in 4.2s
```

Each line starts with its task, dimmed when the output is a terminal. When a task fails, the summary names it and says how to run it alone:

```
✗ error: @acme/ui#build failed with exit code 2
→ hint: Run axle run @acme/ui#build --only to see it by itself.

1 task passed, 1 failed, 1 didn't run to the end in 2.1s
```

### The commands

| Command                                    | What it does                                                         |
| ------------------------------------------ | -------------------------------------------------------------------- |
| `axle run <task>...`                       | runs each task in every package that has it, dependencies first      |
| `axle run web#build`                       | runs one package's task and what it depends on                       |
| `axle run //#lint`                         | runs a script of the root `package.json`                             |
| `axle run <task> --only`                   | runs the named tasks without their dependencies                      |
| `axle run <task> --filter <selector>`      | runs the task in some packages; can be repeated                      |
| `axle run <task> --concurrency <n>`        | at most `n` tasks at once, or a share of the CPU cores such as `50%` |
| `axle run <task> --continue[=<mode>]`      | keeps going after a failure                                          |
| `axle run <task> --log-order <order>`      | `stream` or `grouped`                                                |
| `axle run <task> --output-logs <mode>`     | `full`, `errors-only` or `none`                                      |
| `axle run <task> --dry[=json]`             | shows what would run, and runs nothing                               |
| `axle run <task> --json`                   | one JSON event per line                                              |
| `axle run <task> --profile <file>`         | writes a timeline of the run                                         |
| `axle run <task> -- <arguments>`           | passes arguments to the scripts                                      |
| `axle graph <task>... [--format <format>]` | prints the order as `text`, `dot`, `mermaid` or `json`               |

The [graph explorer](11-graph-explorer-and-ai-agents.md) adds the project graph, the `html` and `svg` formats and `--web` to `axle graph`.

## Rules

### Building the graph

- A task is a package and a script name, written `package#script`.
- A task waits for the same script in every workspace package its package depends on.
- **Transit packages:** a package without the script still takes part in the graph and passes its dependencies through. If `web` uses `ui`, `ui` uses `core`, and `ui` has no `build`, then `web#build` waits for `core#build`.
- Different tasks named in one command, as in `axle run build test`, don't wait for each other unless `dependsOn` in [`axle.toml`](05-configuration.md) orders them.
- **Root tasks** run only when named, as `//#lint`, and wait for nothing.
- A root script that calls Axle for a task that is already running, such as a root `build` of `axle run //#build`, is an error instead of an endless loop. Axle passes the tasks being run to its scripts in `AXLE_TASKS`.

### Cycles

Packages sometimes depend on each other in a circle, often through `devDependencies`.

- A circle with two or more packages that have the script is an error, shown as a chain: `a#build → b#build → a#build`.
- A circle where at most one package has the script can't stop anything, so it is ignored.

### Scripts that never finish

`ui#dev` never ends, so if `web#dev` waited for it, `web#dev` would never start. Unless `persistent` in [`axle.toml`](05-configuration.md) says otherwise, scripts named `dev`, `start`, `serve`, `preview` or `watch` are treated as long-running: they wait for nothing, all start at once and don't count towards `--concurrency`. The [decisions](#decisions) say why.

### Choosing what runs

| Selector         | Selects                                          |
| ---------------- | ------------------------------------------------ |
| `web`, `@acme/*` | packages by name                                 |
| `./apps/*`       | packages by folder                               |
| `web...`         | `web` and everything it depends on               |
| `...ui`          | `ui` and everything that depends on it           |
| `{./apps/*}...`  | the same, for a folder selector                  |
| `!docs`          | leaves packages out, whatever else selected them |

- Several filters add up. Exclusions apply last, and with only exclusions everything else is selected.
- A selected task's dependencies still run, even in packages that weren't selected or were excluded, unless `--only` is given.
- A name that no package has is an error. A pattern that matches nothing is a warning.

### Sharding

`--shard <index>/<count>`, or `AXLE_SHARD`, keeps one CI job's share of a run, so parallel jobs split it without talking to each other:

- The requested tasks are sorted by ID and dealt out in turn, and each job keeps its own with the tasks they wait for. Every job plans from the same commit, so each requested task runs in exactly one job; a dependency runs in each job that needs it, and a remote cache saves the repeats.
- A task with `split = true` whose `arguments` hold `{testFiles}` stays in every job instead, with its share of the test files: the largest file goes to the job with the least so far, which keeps the shares close by size without timing data. A job left with no files for the task leaves it out.
- `axle generate ci --set jobs=4` writes the matrix, `parallel` or parallel steps that give each job its `AXLE_SHARD`.

### Distributed builds

`axle run --distributed` plans the run as usual, then sends the task list to the server under `[cache.remote]` instead of starting the scheduler, and `axle agent` jobs pull tasks from it one at a time:

- The starting job keeps the reporter. It polls the server for finished tasks and replays their events into the same observer the scheduler feeds, so output, the summary, `--summarize`, run reports and the exit code need no second code path.
- An agent runs each task as a child `axle run <package>#<task> --json` and sends back that task's events. The task's dependencies are restored from the remote cache by the child, which is why a build needs the cache readable and writable.
- `--split <count>` lists each requested `split = true` task as that many pieces, named by the task's ID and a shard such as `web#test 2/4`. An agent runs a piece as the same child with `--shard 2/4`, so the files are shared out by the code `--shard` already uses, and the starting job replays the pieces as one task once the last one is in.
- The server owns the order: a task is handed out once what it waits for has passed, and a task whose agent stops sending beats goes to another. The requests are in the website's distributed builds reference, and `axle-server` doesn't answer them.

### Running a task

- Axle runs the script with the repository's package manager, in the package's folder, with no standard input unless the task is `interactive`.
- Arguments after `--` go to the tasks named in the command, not to their dependencies. Package managers differ, so Axle adds the separator only where it is needed:

| Package manager | Command                   | Checked                                                 |
| --------------- | ------------------------- | ------------------------------------------------------- |
| pnpm            | `pnpm run test --watch`   | yes, with 12.21.0: an extra `--` would reach the script |
| npm             | `npm run test -- --watch` | yes, with 11.20.0: without `--`, npm keeps the argument |
| Yarn            | `yarn run test --watch`   | yes, with 1.22.22 and 4.19.0                            |
| Bun             | `bun run test --watch`    | yes, with 1.4.5                                         |

- On Windows, pnpm and npm are `.cmd` files, so Axle looks the program up the way the shell does instead of starting `pnpm` directly.
- Scripts see colours as supported when Axle's own output is coloured, by setting `FORCE_COLOR`, unless `NO_COLOR` is set.
- A missing package manager is an error before anything runs.

### Order, failures and stopping

- As many tasks run at once as there are CPU cores, unless `--concurrency` says otherwise. Ready tasks start in the order of their package's path, so runs are repeatable.
- By default the first failure stops the run: nothing new starts and running tasks are stopped. A task with `retries` fails only once its last try has failed, and a task past its `timeout` is stopped on its own, and killed if it hasn't ended 5 seconds later, then fails with exit code 1.
- `--continue`, or `--continue=always`, runs everything regardless. `--continue=dependencies-successful` runs only the tasks whose dependencies passed.
- Ctrl+C stops every task and everything those tasks started. Axle passes it on and waits for the tasks to finish shutting down, however long their cleanup takes, saying so in the terminal, and a second Ctrl+C ends them at once. Stops Axle makes itself, after a failure or when `axle watch` drops a run for a newer change, end what is left by force after 5 seconds, so nothing can hang CI. The summary says the run was stopped. Interrupts less than half a second apart count as one, because some package managers pass on a Ctrl+C that the terminal has already sent.

| Exit code    | Meaning                                                        |
| ------------ | -------------------------------------------------------------- |
| `0`          | every task passed, or nothing needed to run                    |
| the script's | the first failure's exit code, or 128 plus its signal's number |
| `1`          | Axle couldn't run, and printed an error                        |
| `130`        | stopped with Ctrl+C                                            |

### Output

- `--log-order stream` prints lines as they come. `grouped` prints a task's output together when it ends. The default is `grouped` when the `CI` variable is set and `stream` otherwise.
- `--output-logs errors-only` prints a task's output only if it fails.
- Output is passed on a line at a time and unchanged, except that colours are removed when Axle's own output isn't coloured, so a half-written line from one task never mixes with another's.

`--json` prints only events, one per line, and task output becomes an event too:

```json
{ "run": 1, "event": "run-started", "protocol": 1, "tasks": 3, "concurrency": 16 }
{ "run": 1, "event": "task-started", "task": "@acme/core#build" }
{ "run": 1, "event": "output", "task": "@acme/core#build", "stream": "stdout", "line": "> tsc -p ." }
{ "run": 1, "event": "task-finished", "task": "@acme/core#build", "status": "passed", "exitCode": 0, "durationMs": 1180 }
{ "run": 1, "event": "run-finished", "passed": 3, "cached": 0, "failed": 0, "skipped": 0, "durationMs": 4210 }
```

An error from Axle itself is an event too: `{ "run": 1, "event": "error", "code", "message", "hint" }`. [Foundations](foundations.md) made these events a versioned protocol. `--dry=json`, or `--dry` with `--json`, prints the plan: each task with its package, folder, command and the tasks it waits for.

### After a run

- `--summarize` writes `.axle/runs/<time>.json`, a report of every task with its hash, inputs, status and when it started and ended, and beside it an `.html` page that shows the run as a timeline. The page is the files in `inspector/` with the report written into it, so it opens from disk with no server.
- With `OTEL_EXPORTER_OTLP_ENDPOINT` or `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` set, the run goes to that OpenTelemetry collector as one trace, a span for the run and one for each task with its package, status, hash and cache hit. It is sent once the run has ended, over OTLP/HTTP with JSON and the standard `OTEL_*` variables, so no agent or SDK is needed. A collector that can't be reached is the warning `telemetry-not-sent`, never a failed run, and gRPC, which would need a much larger client, is the warning `telemetry-protocol-unsupported`.

### Single-package repositories

If no folder above has a workspace, the nearest folder with a `package.json` is a repository with one package. `axle list` and `axle run` work there, with the folder's name when `package.json` has none. A `pnpm-workspace.yaml` that only holds settings, without a `packages` list, is such a repository too. A package nested inside a monorepo still belongs to the monorepo. "No package.json found" replaces "no monorepo found".

### Errors

| Problem                                            | Message names                                         |
| -------------------------------------------------- | ----------------------------------------------------- |
| No package has the task                            | the task, and the closest script name if there is one |
| No package has that name in a filter or `pkg#task` | the name, and the closest package name                |
| A filter isn't valid                               | the filter and the reason                             |
| A name isn't a task, such as `#build`              | the name                                              |
| Tasks wait for each other in a circle              | the chain                                             |
| A root script starts Axle on itself                | the task                                              |
| The package manager isn't installed                | its name and how to install it                        |
| A task failed                                      | the task and its exit code                            |
| An option has a wrong value                        | the option and the values it takes                    |
| The profile can't be written                       | the file and the system's reason                      |

Each gets a hint and a page under Messages. If the selected packages don't have the task but others do, that is a warning and exit code 0.

## Code

- **`axle-task-graph`** turns a `Workspace` and a request into a graph, checks it for circles and gives the order. It starts no processes, so it is easy to test.
- **`axle-run`** schedules the graph, starts and stops the processes, and reports events. It takes the package manager's command as a value, so tests can give it another program.
- **`axle-profile`** turns events into a timeline file.
- **`axle-ui`** prints the labelled lines and the summary.
- **`axle-repository`** finds single-package repositories.
- **`axle-cli`** reads the arguments and connects the rest.

```rust
pub struct TaskId { pub package: String, pub script: String }

pub struct Plan { pub tasks: Vec<Task>, pub warnings: Vec<Warning> }

pub struct Task {
    pub id: TaskId,
    pub folder: RelativePath,
    pub waits_for: Vec<usize>,
    pub kind: TaskKind,
    pub requested: bool,
}

pub enum TaskKind { Script, LongRunning }

pub fn plan(workspace: &Workspace, request: &Request) -> Result<Plan, Error>
```

Everything that prints, `--json` and `--profile` included, reads one stream of events, so they can't disagree.

Crates, each at its latest version and checked by `cargo deny`:

- `rustix` to stop a task together with everything it started, as a process group, on Linux and macOS. On Windows Axle uses the system's `taskkill`. A library that puts each task in a Windows job object was tried first and added about 40 ms to every task.
- `ctrlc` for Ctrl+C, and `which` for finding the package manager on Windows.
- `clap` for the arguments: there are now enough options that parsing them by hand would repeat a lot, and `clap_complete` writes `axle completion`'s scripts from the same definitions, so they can't miss an option.
- No graph library and no async runtime in the runner: ordering tasks is a short, well-known algorithm, and a few threads per running task are enough. The speed budgets show if that is wrong.

## Tests

- **The graph:** unit and integration tests in `axle-task-graph` for order, transit packages, circles of both kinds, several tasks, root tasks, `--only` and every selector.
- **The runner:** integration tests in `axle-run` with a small test program instead of a package manager, for parallelism, the concurrency limit, each `--continue` mode, exit codes, stopping and log order. No task may start before the tasks it waits for have finished.
- **The command:** `axle-cli` runs real scripts in fixtures. New ones in `tests/fixtures/`: `tasks`, with a diamond of dependencies, transit packages, a failing task and root tasks, and `circle`. A single-package repository is a temporary folder, because inside this repository it would belong to Axle's own monorepo.
- **Package managers:** CI installs pnpm, npm, Yarn 1, Yarn 4, Bun, nub and aube, and runs a script with arguments through each. Yarn, Bun, nub and aube aren't needed on a contributor's machine: without them, those tests are skipped locally, and CI fails if one is missing there.
- **Systems:** CI runs all of it on Windows, macOS and Linux, including stopping a task that has started another process.

### Speed

`axle-benchmarks` holds the budgets, the discovery one included. The start-up test stays in `axle-cli`, which has the binary:

- Planning `axle run build` across 1,000 packages takes under 150 ms, discovery included.
- Axle adds under 5 ms to each task, compared with starting the same program directly.

## Out of scope

- Caching, and with it `--output-logs new-only` and `hash-only`: the [local cache](04-local-cache.md).
- Git ranges and `--affected`: [affected projects](03-affected-projects.md).
- `axle.toml`, and with it `persistent`, `with`, `exclusive`, ready checks, tags and ordering different tasks: [configuration](05-configuration.md).
- Typing into a task and the [terminal UI](06-terminal-ui.md).

## Decisions

- **How scripts start.** Through the package manager. Starting a script that does nothing took about 137 ms through pnpm, 741 ms through npm and 24 ms in a plain shell, on one Windows machine, so running scripts directly could be much faster in repositories with many short tasks. But Axle would have to copy what each package manager does: `PATH`, `npm_*` variables, `pre` and `post` scripts and their settings. Running scripts directly isn't built; it would be its own step, behind tests that compare the two.
- **Long-running scripts.** The five built-in names, which `persistent` in `axle.toml` overrides. Without them `axle run dev` would hang in most monorepos. `start` is the risky name, since some projects use it for a command that ends.
- **The root package in `axle list`.** Left out. Root tasks are asked for by name, and the list stays about the packages.
- **What the first failure does to running tasks.** It stops them, so CI ends sooner.
