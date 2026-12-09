# Design: checking inputs in a sandbox

`axle run --check-inputs` reports tasks whose inputs leave out a file they use. On Linux Axle follows every file a task opens, as [configuration](05-configuration.md#noticing-undeclared-inputs) describes. macOS and Windows have no way to do that which works without administrator rights or code Axle's ban on `unsafe` rules out: Windows reports file access to kernel event tracing only for administrators, and macOS needs root or an entitlement, and strips the environment variables an interposed library would need from every program it protects. So on those systems Axle checks the result instead: it runs the task a second time in a copy of the repository that holds only what the task declares, and reports it if it fails there or writes different outputs.

## What the user sees

```sh
axle run build --check-inputs
axle run build --check-inputs=error --check-inputs-with=sandbox
```

```text
warning: @acme/web#build: failed when given only its inputs
hint: Its output from that run is above. Add the files it needs to the task's inputs in axle.toml.
warning: @acme/web#build: wrote a different packages/web/dist/index.js when given only its inputs
hint: Add the files it's made from to the task's inputs in axle.toml, or make the task write the same file every time.
```

- `--check-inputs`, `checkInputs` and `AXLE_CHECK_INPUTS` work as before, with `warn` and `error`. With `error`, a task the check reports fails with `Axle failed this task: it didn't do the same with only its inputs` in its output.
- `--check-inputs-with`, `checkInputsWith` under `[run]` or `AXLE_CHECK_INPUTS_WITH` picks the way: `tracing`, the default on Linux, or `sandbox`, the default on macOS and Windows. `tracing` elsewhere is the error `check-inputs-needs-linux`.
- A task that fails in the copy gets its output from there after a line saying so, so the missing file is usually named in the error it printed.
- Each finding is an `input-warning` event, as on Linux, with a `reason`: `read` with the `file` read, on Linux; `failed`, with no file; or `differs` with the output `file` that differed.

## Which tasks

- A task is checked when it ran and passed. Tasks from the cache, failed or stopped tasks, persistent and interactive tasks, tasks with `cache = false`, which may deploy or publish and shouldn't run twice, and tasks a plugin runs in a batch aren't.
- The real run comes first and is what the user gets: its output, its exit code, its files and what the cache stores. The second run only adds warnings, or with `error` fails the task, before its result is stored.

## What goes in the copy

The copy is a new folder in the system's temporary folder, outside the repository, so a tool looking upwards for a configuration file or `.git` doesn't find the real repository's.

- **The task's inputs**, exactly the files `axle-hash` hashes for it: its own files or those its `inputs` name, and the root's files or the `globalInputs`.
- **What the tasks it waits for declare**, directly or not: their inputs, and the files their `outputs` match, which the real run has just made or restored from the cache. A task with no `outputs` gives every file in its folder. This is what tracing on Linux counts as declared, so both ways agree on what an undeclared input is.
- **What starting a task needs**: each task's `package.json`, the root's `package.json`, `pnpm-workspace.yaml`, `.pnpmfile.cjs`, `.npmrc`, `.yarnrc`, `.yarnrc.yml`, `bunfig.toml`, the lockfile and Yarn's `.pnp.cjs` and `.pnp.loader.mjs`, so the package manager can start the script even when `inputs` leave them out.
- **Installed packages**: every `node_modules` beside or above a copied file, and the root's `.yarn`.

Files are copied, not linked, so a task that writes to an input writes to the copy. Installed packages are linked, since copying `node_modules` for every task would take longer than most tasks. A `node_modules` in the copy is a real folder holding one link for each package in the real one:

- Folders are linked, with a junction on Windows, which needs no administrator rights or developer mode, and a symbolic link elsewhere. Files directly inside, such as `.modules.yaml`, are copied, since a symbolic link to a file needs those rights on Windows. A scope folder such as `@acme` is a real folder with a link for each package in it.
- A link to a workspace package points at that package's folder in the copy, not in the repository, so a package the task doesn't depend on is empty there, as it should be.
- Hidden folders other than `.bin` and `.pnpm`, such as `.cache` and `.vite`, are tools' caches and are left out, so a task starts without them and its cache writes stay in the copy.

The environment is the one the real run gets, strict mode included, with `AXLE_ROOT` naming the copy.

## Comparing

- Axle notes the task's folder before and after each run and works out its outputs the way the cache does: the files its `outputs` match that the run made or changed, or without `outputs`, the ignored files it made in the top-level folders it wrote to.
- A file that only one run made, or that differs between them, is reported. Before comparing, the copy's path in a file is replaced with the repository's, so a tool writing absolute paths doesn't make a difference on its own.
- A task without `outputs` runs alone in its folder during the check, as when the cache stores it, so another task's files aren't taken for its outputs.

## Safety

- The copy is never inside the repository, and nothing is copied from outside it: a path with `..` or a root is skipped.
- Nothing links into the repository except its installed packages, and the task's caches in them are left out. A task that writes inside an installed package itself would still write to the real one, as it would in the real run.
- The copy is removed when the check ends, also when it fails or the run is stopped with Ctrl+C. Removing it removes links without following them, which a test checks on every system. A process killed outright leaves it in the temporary folder, which the system clears.

## What it can't catch

- A task that reads an undeclared file but writes the same outputs without it, such as a linter's configuration that changes nothing today, or a file the task reads only to print it. Tracing on Linux catches those.
- An undeclared file that is also in the copy for another reason, such as a file in an installed package, or in a folder of a task it waits for.
- Files outside the repository and the environment, which both runs share.

It can also report a task whose inputs are complete:

- A task whose outputs change from run to run, such as a build time, a random identifier or the order of files written in parallel.
- A tool that follows links to where installed packages really are and writes those paths, such as a bundler's source maps or module identifiers for packages in `node_modules`.
- A task that needs Git's history, which the copy doesn't have.

And it costs a second run of every checked task, plus copying its inputs, so it belongs in a check run, such as a nightly CI job, like tracing.

## Code

- **`axle-task-access`** has `Sandbox`, which makes the copy from a list of files, links installed packages, compares a file in it with the repository's and removes it when dropped. The tracer is still Linux only.
- **`axle-engine`**'s `checking` gives `axle-run` a `Trial` for each task: what goes in the copy and which outputs differ.
- **`axle-run`** notes the outputs before the real run, then runs the task again in the copy and turns what differs into `input-warning` events.
- **`axle-config`** and **`axle-cli`** read `checkInputsWith`, `--check-inputs-with` and `AXLE_CHECK_INPUTS_WITH`.

```rust
// axle-task-access
pub struct Sandbox { /* … */ }
impl Sandbox {
    pub fn new(real: &Path, files: &BTreeSet<String>) -> io::Result<Self>
    pub fn root(&self) -> &Path
    pub fn same(&self, file: &str) -> bool
}

// axle-run
pub trait Inputs {
    fn undeclared(&self, place: usize, read: &BTreeSet<PathBuf>, since: SystemTime) -> Vec<String>;
    fn trial(&self, place: usize) -> Option<Box<dyn Trial + '_>>;
}
pub trait Trial {
    fn copy(&mut self) -> io::Result<PathBuf>;
    fn differences(&mut self) -> io::Result<Vec<String>>;
}
```

The `junction` crate creates junctions on Windows, and `tempfile` makes the folder and removes it.

## Tests

- **`axle-task-access`:** the copy holds only the files named, never one from outside the repository; installed packages are linked but their caches aren't; a link to a workspace package points into the copy; removing the copy leaves what its links point to; paths of the copy are compared as the repository's.
- **`axle-cli`**, on every system with `--check-inputs-with=sandbox`, so Linux runs them too: a task that needs an undeclared file is reported as `failed`, and with `error` fails; one whose output depends on an undeclared file is reported as `differs`; one that declares its inputs, and one with `cache = false`, aren't; a task gets the outputs of the tasks it waits for; nothing is left in the temporary folder.
- The macOS CI job runs the same tests, which is where the symbolic links and `/private` temporary paths of macOS are checked.

## Decisions

1. **Check the result, not the reads.** Without tracing, a run can't tell which files a task opened, only what it did. Running it where undeclared files don't exist turns a missing input into a failure or a different output, which is what a stale cache entry would cause.
2. **The real run first, the copy second.** The user gets exactly what a run without the check gives, and the tasks it waits for have made or restored their outputs by then, so the copy gets them from the repository without a second cache restore.
3. **Inputs and outputs are copied; installed packages are linked.** Copying `node_modules` for each task would cost more than the task, and tasks don't write there. Linking package by package rather than the whole folder keeps tools' caches and workspace packages inside the copy.
4. **Junctions on Windows.** They link folders without administrator rights or developer mode, which symbolic links need. Files are never linked, so file links aren't needed.
5. **The sandbox is also offered on Linux, through `checkInputsWith = "sandbox"`, but isn't its default.** Tracing is more precise and runs a task once, so it stays the default. The sandbox helps where tracing isn't allowed, such as containers that block `ptrace`, catches a task that lists a folder rather than opening its files, and lets Linux CI test the code macOS and Windows run.
6. **`cache = false` tasks aren't checked.** Their inputs don't matter, since nothing is restored for them, and running a deploy or a publish twice could do harm.
7. **Outputs are compared after replacing the copy's path with the repository's.** Tools often write absolute paths, and without this every such task would be reported.
