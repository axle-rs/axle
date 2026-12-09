# Design: watch mode

`axle run` answers "is everything up to date?" once. Watch mode keeps answering it while you work: save a file and exactly the tasks it affects run again, from the cache where they can. The editor's view of the repository stays current the same way, without a refresh button.

## What the user sees

```sh
axle watch build test
```

- `axle watch` takes the tasks, filters and options of `axle run`. It runs them once, then waits. When files change, it works out which tasks those changes affect and runs only those, and the tasks that depend on them.
- Each run is announced with the files that started it:

```text
Changed packages/core/src/index.ts
core#build  ✓ 1.2s
web#build   ✓ 3.4s
Waiting for changes. Press Ctrl+C to stop.
```

- A change that comes while a run is going stops that run and starts the next one with everything that changed since the last complete run. A task that was stopped, or failed, runs again on the next change even when its own files didn't change.
- Persistent tasks, such as a dev server, start once and keep running. They usually reload on their own; a task with `restart = true` in `axle.toml` is restarted instead, after a run, when a file in its package changed or a task it waits for ran again.
- Every run reads the repository again, so a change to an `axle.toml`, a `package.json` or a lockfile picks up a new package or task without starting over. A mistake in one is shown, and watching goes on until it's fixed.
- `--json` prints the same events as `axle run --json`. Each run has its own `run` number, and a `watch-change` event with the changed files starts every run after the first.
- Ctrl+C stops every task and ends the session.

Files Git ignores never start a run, nor do `.git`, `.axle` and `node_modules`. `[watch]` in the root `axle.toml` ignores more:

```toml
[watch]
ignore = ["**/*.log", "docs/**"]
```

### One address for the dev servers

An app often has a frontend and an API on different ports, and the browser needs both on one origin for cookies and relative URLs. `[proxy]` in the root `axle.toml` gives them one:

```toml
[proxy]
port = 3000
routes = { "/" = 5173, "/api" = 4000 }
```

When `axle run` or `axle watch` plans a persistent task, it listens on `localhost:3000` before the tasks start and says where each path goes. Each request goes to the route with the longest path that it starts with, on whole path segments, with `X-Forwarded-*` headers. WebSocket upgrades are passed through untouched, so hot reloading works through it. A dev server that isn't listening yet gets a page saying so instead of a dropped connection, and a port another program has is the warning `proxy-not-started`, never a failed run.

### In the editor

The VS Code extension and the JetBrains plugin start `axle daemon` for the repository. It keeps the repository loaded, watches its files, and tells the editor when something changed, so the tasks view, its cache status and the code lenses update as you save. When the daemon can't start, the editors fall back to running `axle` for each refresh, as the [editor extensions](07-editor-extensions.md) describe.

## How it works

- **Which tasks run.** After every change, Axle reads the repository again, plans the request and hashes every task, exactly as `axle run` does. Reading it is cheap: plugins' answers are kept until a file they read changes. A task runs again when its hash differs from the one it had when it last passed, when it has no hash yet because it waits on a dependency's outputs and a dependency runs, or when it didn't pass last time. Everything else is already up to date and isn't shown. Since a task's hash covers its dependencies, a change reaches every task downstream without a second rule.
- **One run per change.** Each change starts a new run of the scheduler through the same code as `axle run`, with only the chosen tasks and the dependencies between them. The scheduler itself never loops.
- **Persistent tasks live in the first run.** The first run plans everything, persistent tasks included, and those keep it alive. Changes wait until its other tasks finish; later runs leave persistent tasks out and count them as running. Persistent tasks aren't hashed, so a task with `restart = true` is restarted by sending `Restart` to the first run once a later run finishes, when a file in its package changed or a task it waits for ran.
- **Files that tasks write don't loop.** A task's outputs aren't among its inputs, so a build writing `dist` changes no hash and runs nothing again, even when `dist` isn't ignored.
- **Bursts are one change.** Events are collected until the files have been quiet for 100 milliseconds, so a formatter saving twenty files, or a branch switch, starts one run.

### The daemon

`axle daemon` speaks JSON-RPC 2.0 over standard input and output, one message per line, like plugins and the language server's clients:

- `list` → the JSON of `axle list --json`.
- `rehearse` `{ tasks }` → the JSON of `axle run <tasks> --dry=json`, with each task's cache status.
- The notification `changed` `{ files }` from the daemon when files change, after the same quiet period. The editor asks again.
- `shutdown`, then `exit`, or the end of its input, stops it.

It keeps the loaded repository between questions and only reads it again when a configuration file changes. Each editor window starts its own daemon and stops it when it closes, so there is no background process to find, share or clean up after.

## Code

- **`axle-filewatch`:** `watch(root, ignore)` watches the repository with `notify` and sends batches of changed files, relative to the root, after the quiet period. It leaves out what Git ignores, using the `.gitignore` files of the repository and reading them again when one changes, plus `.git`, `.axle`, `node_modules` and the `[watch]` globs.
- **`axle-config`:** `[watch]` with `ignore`, and `restart` on a task, in the schema.
- **`axle-run`:** the `watch-change` event, and the run number every event already carries.
- **`axle-engine`:** `watching::Selection`, which remembers the hash each task had when it last passed and chooses the tasks of the next run, and `watching::narrow`, which cuts the plan down to them; the cache hook hashes tasks even with the cache off, so every finished task has a hash to remember.
- **`axle-daemon`:** the server behind `axle daemon`: the protocol, the watching and the `changed` notifications. The CLI gives it its answers with the same code as `axle list --json` and `axle run --dry=json`, so the two can't drift apart.
- **`axle-proxy`:** the proxy behind `[proxy]`: a thread for each connection and plain blocking sockets, which is plenty for one developer's browser and needs no async runtime. It remembers which address of a host answered, so `localhost` doesn't wait on IPv6 first every time on Windows.
- **`axle-cli`:** `axle watch` and `axle daemon`, and starting the proxy for both `axle watch` and `axle run`.
- **Editors:** both start the daemon and refresh on `changed`.

## Tests

- **Watcher:** writing, renaming and deleting files reports them once per burst; ignored files and folders report nothing.
- **Selection:** unit tests for a changed file, a change reaching dependents, a failed task, a stopped task, a task waiting on outputs, and a persistent task with and without `restart`.
- **`axle watch`:** an end-to-end test on a fixture: the first run, then editing one package's file re-runs exactly that package's task and its dependents, and editing an ignored file runs nothing.
- **Daemon:** a test that sends `list` and `rehearse`, edits a file, and receives `changed`; the VS Code integration test checks the tasks view updates after a save.

## Out of scope

- A terminal UI view for `axle watch`. Watch mode prints as `axle run --ui stream` does; a watch view in the terminal UI isn't built.
- A daemon shared between editors and terminals, or one that outlives its editor. Starting one per window costs a second at most and can never go stale.
- Hashing only the changed files. `axle run` already reads the file IDs Git keeps, which takes milliseconds in the fixtures and the benchmarks; [foundations](foundations.md#hashes-and-the-cache) names `Files::update` for this, and it waits until a measurement shows it's needed.

## Decisions

1. **A run is chosen by comparing hashes,** not by matching changed paths against inputs. Hashes are already exact about inputs, dependencies, environment variables and lockfiles, so watch mode can't disagree with `axle run` about what's out of date.
2. **A change stops the run in progress** rather than waiting for it, so a save never waits behind a build of the previous one. Stopped tasks run again in the next run.
3. **The daemon is started by each editor over standard input and output,** not as a shared background service on a socket. It needs no discovery, locking or version checks, and dies with its editor.
4. **Incremental hashing waits for a measurement.** Reading the file IDs Git keeps takes milliseconds, so updating them from file events would add code for no gain yet; [foundations](foundations.md#hashes-and-the-cache) says the same.
5. **Persistent tasks stay in the first run,** so a dev server and the builds it waits for start together the way they do in `axle run`.
6. **The daemon gets its answers from the CLI,** through an `Answers` trait that `axle daemon` fills with the code behind `axle list --json` and `axle run --dry=json`, instead of moving that JSON into the engine first. `axle-daemon` keeps the protocol and the watching, and the answers can't drift from the commands. The MCP server didn't need the JSON moved either, since it runs `axle` for each call.
