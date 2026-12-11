# Design: local cache

Axle remembers what each task produced. When a task's inputs haven't changed since a run that passed, Axle puts back its files and prints its output again instead of running it. It builds on the [task graph and runner](02-task-graph-and-runner.md) and the lockfile reader of [affected projects](03-affected-projects.md).

## What the user sees

The first run is the same as without a cache:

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

The second run, with nothing changed:

```
Running build in 3 packages with pnpm, up to 16 tasks at once.

@acme/core#build  cached, replaying output (3f9a1c27)
@acme/core#build  > tsc -p .
@acme/ui#build    cached, replaying output (b81e04d2)
@acme/ui#build    > vite build
@acme/ui#build    built in 812ms
@acme/web#build   cached, replaying output (6c0d5e93)
@acme/web#build   > next build

✓ 3 tasks passed in 0.1s, all 3 from the cache
```

After an edit in `@acme/ui`, only `@acme/ui#build` and `@acme/web#build` run, and the summary reads `✓ 3 tasks passed in 2.9s, 1 from the cache`.

To ask why a task ran instead of coming from the cache:

```sh
axle why miss @acme/web#build
```

```
@acme/web#build ran because its inputs changed since its last cached run, 2 hours ago:

  packages/ui/src/button.tsx changed, through @acme/ui#build
  NEXT_PUBLIC_API_URL changed
```

### The commands

| Command                                      | What it does                                                       |
| -------------------------------------------- | ------------------------------------------------------------------ |
| `axle run <task>`                            | uses the cache for every task that can be cached                   |
| `axle run <task> --force`                    | runs every task, ignoring the cache, and stores the new results    |
| `axle run <task> --cache <mode>`             | `local:rw` (the default), `local:r`, `local:w` or `none`           |
| `axle run <task> --output-logs new-only`     | prints the output of tasks that ran, and one line for cached ones  |
| `axle run <task> --output-logs hash-only`    | prints one line with the hash for every task, and no output        |
| `axle run <task> --env-mode <mode>`          | `strict` (the default) or `loose`; see [environment](#environment) |
| `axle run <task> --summarize`                | writes a JSON report of the run to `.axle/runs/`                   |
| `axle run <task> --dry[=json]`               | shows each task's hash and whether it would come from the cache    |
| `axle why miss <task>`                       | says what changed since the task's last cached run                 |
| `axle cache status`                          | shows where the cache is, how big it is and its limits             |
| `axle cache clean [--older-than <duration>]` | removes every entry, or those not used for that long, such as `7d` |
| `axle cache clean --remote [--yes]`          | removes the team's entries from the remote cache, after asking     |

`--cache` also comes from `AXLE_CACHE`, `--env-mode` from `AXLE_ENV_MODE` and the cache folder from `AXLE_CACHE_DIR`. The [remote cache](10-remote-cache.md) adds a `remote:` part to `--cache`.

### `axle.toml`, the first part

[Configuration](05-configuration.md) describes the whole of `axle.toml`. These are the few keys the cache can't do without, in the `axle.toml` at the repository root. The [decisions](#decisions) say why they live there.

```toml
globalEnv = ["API_URL"]
globalPassThroughEnv = ["AWS_PROFILE"]
frameworkEnv = true

[tasks.build]
outputs = ["dist/**", "!dist/**/*.map"]
env = ["SENTRY_RELEASE"]

[tasks.deploy]
cache = false
```

| Key                           | Meaning                                                                          |
| ----------------------------- | -------------------------------------------------------------------------------- |
| `globalEnv`                   | variables every task reads: hashed, and passed to the task                       |
| `globalPassThroughEnv`        | variables every task gets but that don't change the hash, such as credentials    |
| `frameworkEnv`                | `false` stops Axle adding the variables of the frameworks it finds               |
| `tasks.<name>.outputs`        | the files the task makes, as globs relative to the package; `!` leaves files out |
| `tasks.<name>.env`            | more variables that task reads                                                   |
| `tasks.<name>.passThroughEnv` | more variables that task gets without hashing them                               |
| `tasks.<name>.cache`          | `false` means the task always runs and is never stored                           |

The two root keys were first called `env` and `passThroughEnv`; [`axle migrate`](12-generators-and-migrations.md) renames them. A key Axle doesn't know is an error that names the file, the line and the keys allowed there, so a typo can't silently do nothing.

## Rules

### What can be cached

- A task is cached when it passes. A failed or stopped task is never stored, so it runs again next time.
- Long-running tasks (`dev`, `start`, `serve`, `preview` and `watch`) and tasks with `cache = false` are never cached.
- Root tasks such as `//#lint` are cached, and every file in the repository is one of their inputs.
- A task that changes one of its own inputs, such as a formatter that rewrites source files, isn't stored, and Axle says so once. Putting back a cached result would hide the change from the next run's hash.

### What goes into the hash

A task's hash covers everything that could change what it does:

| Input                      | What exactly                                                                                                          |
| -------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| The task                   | its package and script name, and arguments after `--` if it was named; the command counts through `package.json`      |
| The package's files        | every file in the package folder that Git tracks or would track, so new and edited files count before a commit        |
| The files outside packages | every such file, as with `--affected`: Axle can't know which packages read a root `tsconfig.json`                     |
| `.env` files               | `.env`, `.env.local`, `.env.<mode>` and `.env.<mode>.local` in the package, when a framework that reads them is found |
| The lockfile               | the package versions the package uses, directly and through others, from `axle-lockfiles`                             |
| Dependency tasks           | the hashes of the tasks it waits for                                                                                  |
| Transit packages           | the files of workspace packages it uses that don't have the script, since their source is often read directly         |
| Environment variables      | the names and values of those listed in `globalEnv` and `env`, and those of the frameworks found                      |
| Commands                   | the output of each command among its `inputs`; see [inputs from a command's output](16-command-inputs.md)             |
| Where it runs              | the operating system, the processor type, the package manager, the `node` program and the version of Axle             |

- Files are identified the way Git identifies them, by the ID of their content as Git would store it, after its line-ending filters, so a file has the same ID before and after it is committed, and Git can supply the IDs of unchanged files without Axle reading them. An executable file's ID ends in `+x`, from Git's index for unchanged files and from the file system for changed ones on macOS and Linux, so making a script executable changes the hash; on Windows, which has no such bit, it comes from the index.
- `inputs` and `globalInputs` in [configuration](05-configuration.md#inputs) narrow the two rows of files.
- Files in nested packages belong to those packages, as for `--affected`. Files Git ignores, such as `node_modules` and build output, are never inputs, except the `.env` files above. Neither are files Git doesn't track that match the task's own declared `outputs`, so an output folder missing from `.gitignore` doesn't stop the task from being cached.
- If the lockfile can't be read, the whole file is hashed instead, and Axle warns as `--affected` does.
- The `node` program is identified by its path, size and modification time, which is enough to notice another Node version without starting it.
- A new version of Axle starts with an empty cache in effect, so a change to how Axle runs tasks can never give an old result.
- The hash is computed with `--only` too: tasks that don't run still count through their hashes.

### Outputs

- With `outputs` in `axle.toml`, the files matching those globs after the task are its outputs. A `node_modules` folder inside an output folder, such as the one Nuxt bundles into `.output/server`, is part of the outputs; the package's own `node_modules` never is.
- Without them, Axle finds the outputs itself: every file Git ignores in the folders of the package that the task created, changed or removed files in, leaving out `node_modules`, `.env` files and the cache folders of the frameworks it finds, such as `.next/cache`. Taking whole folders keeps files the task left untouched because they were already up to date.
- So that this is exact, two tasks of the same package that both find their outputs this way don't run at the same time. Tasks of different packages still run side by side, and declaring `outputs` removes the limit. The [decisions](#decisions) say why.
- Files a task writes outside its package folder aren't found. The `{root}/` prefix lets a task declare them in `outputs`.

### A cache hit

- Axle writes back the outputs, removes the files the task removed, and prints the stored output through the same path as live output, so `--log-order`, colours and `--json` behave as they would for a run.
- Files come back with their contents, their executable bit and symbolic links as they were. A restore matches a fresh run exactly; this is what the tests check above all.
- If the outputs on disk are already the ones in the entry, because the last run made or restored them, Axle leaves them alone and only replays the output. This is what makes a full hit fast.
- A damaged entry counts as a miss: Axle warns, removes it, and runs the task.

### Environment

- **Strict, the default:** a task gets only the variables it needs to run (such as `PATH`, `HOME`, `TEMP` and `SystemRoot`), those in `globalEnv`, `globalPassThroughEnv`, `env` and `passThroughEnv`, and the variables of the frameworks found. Anything else is left out, so a task can't depend on a variable without it being hashed.
- **Loose:** a task gets every variable, as it would without a cache, and only the listed ones are hashed.
- **Frameworks:** Axle finds the frameworks a package uses from its dependencies and adds the variables they build into the code, such as `NEXT_PUBLIC_*` for Next.js and `VITE_*` for Vite. `frameworkEnv = false` turns this off.
- When a task fails in strict mode, the hint says how many variables were left out and how to list them in `env`, since a missing variable is the most likely reason.
- Values are hashed but never stored or printed, so secrets don't end up in the cache, in `--summarize` or in `axle why miss`.

### Where the cache lives

| System  | Folder                                     |
| ------- | ------------------------------------------ |
| Linux   | `$XDG_CACHE_HOME/axle`, or `~/.cache/axle` |
| macOS   | `~/Library/Caches/axle`                    |
| Windows | `%LOCALAPPDATA%\axle\cache`                |

- `AXLE_CACHE_DIR` chooses another folder.
- The cache is shared by every checkout and worktree on the machine, so a second clone of the same repository starts warm.
- Each entry is one file named after its hash, holding the outputs, the output log and a description of the inputs, compressed together. Entries are written to a temporary file and renamed, so two runs at once never see half an entry.
- **Eviction:** after a run, at most once a day, Axle removes entries that haven't been used for 14 days, then the least recently used ones until the cache is under 10 GB. `maxAge` and `maxSize` under `[cache]` change both limits.

### Output

- `--output-logs full` (the default) replays a cached task's output after a line that says it came from the cache, with its hash. `new-only` prints only that line for cached tasks. `hash-only` prints only a line with each task's hash. `errors-only` and `none` work as they do without a cache.
- The summary says how many tasks came from the cache.
- `--json` adds a `cached` status to `task-finished` and a `hash` to `task-started`, and the replayed output comes as `output` events.
- `--dry=json` adds each task's `hash` and `cache`, which is `hit`, `miss` or `off`.
- `--summarize` writes `.axle/runs/<time>.json`: each task with its hash, its status, its time and the description of its inputs, with variable names but no values. Axle puts a `.gitignore` in `.axle/`, so the reports are never committed.

### Explaining misses

- Axle remembers, for each task in each checkout, the hash of its last stored run. `axle why miss <task>` compares the inputs of that run with the current ones and says what differs in plain language: files added, changed or removed, variables changed, lockfile versions such as `is-odd 3.0.0 → 3.0.1`, the command, or a dependency task that missed, followed down to what changed there.
- If the task would come from the cache, it says so. If it was never stored, it says why it can't be, such as `cache = false`, or that it has never passed.

### Errors and warnings

| Problem                                           | Kind    | Message names                                                         |
| ------------------------------------------------- | ------- | --------------------------------------------------------------------- |
| `axle.toml` can't be read or has a wrong value    | error   | the file, the line and what was expected                              |
| `axle.toml` has an unknown key                    | error   | the file, the line and the keys allowed there                         |
| The cache folder can't be created or written      | warning | the folder and the system's reason; the run goes on without the cache |
| A cache entry is damaged                          | warning | the task and the hash; the task runs                                  |
| Outputs can't be written back                     | warning | the file and the system's reason; the task runs                       |
| A task changed its own inputs, so it isn't stored | warning | the task and the first files it changed                               |
| `axle why miss` names no task                     | error   | the name, and an example of one package's task                        |

Each gets a hint and a page under Messages.

## Code

- **`axle-hash`** collects the IDs of the repository's files, then builds each task's description of inputs and its hash. In a Git repository, `git ls-files --stage` and `git ls-files --modified --deleted --others --exclude-standard` give the IDs of unchanged files and the list of changed ones, in two commands run at the same time; only changed and untracked files are read, by one `git hash-object --stdin-paths`, which applies the repository's filters and attributes. Outside Git, it walks the folder, following `.gitignore`, and reads every file.
- **`axle-cache`** stores, finds, restores and evicts entries, and finds a task's outputs by comparing the package folder before and after it runs.
- **`axle-frameworks`** maps dependencies to frameworks: their variable prefixes, whether they read `.env` files, and their cache folders.
- **`axle-config`** reads `axle.toml`.
- **`axle-run`** asks the cache before starting a task and stores its result after, and limits tasks of one package that find their outputs.
- **`axle-cli`** adds the options, `axle why miss` and `axle cache`.

```rust
// axle-hash
pub struct Files { /* every file's ID, by path */ }
pub fn files(root: &Path) -> Result<Files, Error>
pub struct Inputs { pub task: TaskId, pub command: String, pub arguments: Vec<String>, pub files: Vec<(RelativePath, FileId)>, pub uses: BTreeSet<String>, pub env: Vec<(String, Digest)>, pub dependencies: Vec<Hash>, pub runtime: Runtime }
pub fn hash(inputs: &Inputs) -> Hash
pub fn differences(before: &Inputs, after: &Inputs) -> Vec<Difference>

// axle-cache
pub struct Cache { /* folder and mode */ }
pub fn open(folder: &Path, mode: Mode) -> Result<Cache, Error>
impl Cache {
    pub fn find(&self, hash: &Hash) -> Result<Option<Entry>, Error>
    pub fn store(&self, hash: &Hash, inputs: &Inputs, outputs: &Outputs, log: &[Line]) -> Result<(), Error>
    pub fn restore(&self, entry: &Entry, folder: &Path) -> Result<(), Error>
    pub fn evict(&self, limits: Limits) -> Result<Evicted, Error>
}

// axle-frameworks
pub struct Framework { pub name: &'static str, pub env_prefixes: &'static [&'static str], pub env_files: bool, pub cache_folders: &'static [&'static str] }
pub fn detect<'a>(dependencies: impl Iterator<Item = &'a str>) -> Vec<&'static Framework>
```

Crates, each at its latest version and checked by `cargo deny`:

- `blake3` for task hashes, and `sha1` to give a changed file the same ID Git would. A repository using SHA-256 object IDs adds `sha2`.
- `zstd` and `tar` for entries: one file per entry, quick to write, and much faster to unpack than to rebuild.
- `toml` for `axle.toml`, with its line numbers for errors.
- No crate for the cache folder: three environment variables are enough.

## Tests

Correctness comes first: a cache that is sometimes wrong is worse than no cache.

- **Every input misses:** for each row of the input table, a test changes only that input and checks the task misses, and that changing it back hits again. This covers an edited, added, removed and renamed file, a file outside every package, a `.env` file of a framework, a lockfile version, a dependency's change reaching its dependents, a transit package, a variable in `env`, a framework variable, the command, the arguments, and another `node` program.
- **Nothing else does:** changing an ignored file, `node_modules`, a variable that isn't hashed, another package that isn't a dependency, or the time, gives a hit.
- **A restore equals a run:** for fixtures with each package manager, a test runs each task, saves its outputs, cleans them, restores them from the cache, and compares the two file by file, with executable bits and links, on Windows, macOS and Linux.
- **Outputs:** declared globs with `!`, found outputs, removed files, two tasks of one package, a task writing into `node_modules`, and a formatter changing its own inputs.
- **Environment:** strict mode leaves out an unlisted variable and keeps `PATH`; loose mode passes everything; values never appear in an entry, a report or `axle why miss`.
- **The cache itself:** two runs storing the same entry at once, a damaged entry, a full disk, a read-only folder, eviction by age and by size, and two checkouts sharing a cache.
- **The commands:** `--force`, each `--cache` mode, each `--output-logs` mode, `--dry=json`, `--summarize`, `axle why miss` for each kind of difference, `axle cache status` and `axle cache clean`.
- **`axle.toml`:** each key, a wrong value and an unknown key, each with its message.

### Speed

- Hashing 10,000 unchanged files takes under 200 ms, Git included.
- A full cache hit of `axle run build` across 1,000 packages, each with a few output files, takes under 300 ms.

Both run in a release build on Linux, like the other budgets.

## Out of scope

- The [remote cache](10-remote-cache.md).
- The rest of `axle.toml`, including `inputs`, settings for the eviction limits, and outputs outside the package: [configuration](05-configuration.md).
- Inputs from dependency outputs instead of their source files: `^outputs` in [configuration](05-configuration.md#inputs).
- Noticing files a task reads that aren't inputs: see the decisions.

## Decisions

1. **The cache's settings live in `axle.toml`.** Strict environment, `passThroughEnv`, `cache = false` and declared outputs all need somewhere to be written, and a key in `package.json` or a pile of flags would have had to be replaced once the configuration file came. The cache needs only a few keys, with errors for anything else, and [configuration](05-configuration.md) extends the same file.
2. **Without declared outputs, Axle finds them, and keeps tasks of one package that do so from overlapping.** A fixed list of folders such as `dist` and `build` would miss files in some repositories, and a hit that doesn't match a run is the one thing the cache must never give. Watching the package folder is exact, but only if one task writes there at a time. The cost is less parallelism inside a package; across packages nothing changes, and declaring `outputs` lifts it.
3. **Files outside every package are inputs of every task**, as they affect every package for `--affected`. It keeps `--affected` and the cache in agreement. The price is that a root README change misses everywhere until the repository says which root files matter in `globalInputs`.
4. **Strict environment by default.** It is the only mode where a hit can't come from a different variable. Framework variables are added automatically and the failure hint points at `env`, so the common cases keep working without setup.
5. **Noticing undeclared inputs isn't the cache's job.** Seeing which files a process reads needs a different, system-level mechanism on each of Windows, macOS and Linux, often with administrator rights or code that Axle's rule against `unsafe` forbids. A warning is also only useful where inputs can be declared, so it comes with `inputs`, as an [opt-in check on Linux](05-configuration.md#noticing-undeclared-inputs).
6. **Eviction after 14 days unused, and above 10 GB.** Two weeks covers a holiday without a cold start, and 10 GB holds many full builds of a large repository while staying small next to a typical disk.
