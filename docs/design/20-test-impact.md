# Design: test impact

`--affected` already runs a task only in the packages a change touches. Test impact goes one step further, to files: a test task receives the test files the change can reach, or the changed files themselves, as arguments, so a pull request that edits one button runs the tests that import it rather than every test of every package that depends on it. It builds on [affected projects](03-affected-projects.md), [task-level affected](05-configuration.md#task-level-affected) and the import scanner behind `scanImports` and [boundaries](13-boundaries.md).

## Test runners today

Test runners can already narrow a run to a change, inside the one project they're started in:

- **Vitest:** `vitest related <files>` runs the tests whose module graph, as Vite resolves it, reaches the files given. With no files it runs nothing and passes. A change to the config file or to a file in `forceRerunTriggers` runs everything. `vitest --changed [ref]` asks Git for the files itself.
- **Jest:** `--findRelatedTests <files>` does the same through Jest's module map and needs at least one path. `--onlyChanged` and `--changedSince <ref>` ask Git.
- **Playwright** has `--only-changed [ref]`; Mocha and the Node.js test runner have nothing of the kind.

What a runner can't see is the repository around it. It doesn't know which packages a change affects, so it can't skip a package's tests altogether, and a dependency it loads from another package's build output, rather than its source, hides the source files that changed. It reads Git on its own, so its idea of "changed" can differ from the base `--affected` compares with. And it knows nothing of the cache, so a narrowed run and a full run can't be told apart afterwards.

Axle has the other half: the packages, the comparison, the task graph and the cache. So Axle decides which tasks run and hands each one a list of files, and the runner runs them, narrowing further with its own module graph when the task asks it to. Neither does the other's job.

## What the user sees

```toml
# axle.toml
[tasks.test]
arguments = ["{testFiles}"]
```

```sh
axle run test --affected
```

```
Comparing with main: 1 file changed in 1 package, which 1 other depends on.
Running test in 2 packages with pnpm, up to 16 tasks at once.

@acme/ui#test   > vitest run src/button.test.ts
@acme/web#test  > vitest run src/button.test.tsx
```

The change was to `packages/ui/src/button.ts`. `@acme/ui`'s own test imports it, and `apps/web/src/button.test.tsx` imports `@acme/ui`, so each task gets the test files the change reaches in its package. Tests that reach neither aren't passed, and `@acme/docs`, which doesn't depend on `@acme/ui`, doesn't run at all.

A task that would rather let the runner follow imports itself takes the changed files instead, and says what to run when Axle can't name them:

```toml
[tasks.test]
command = "vitest"
arguments = ["related", "--run", "{changedFiles}"]
fallbackArguments = ["run"]
```

To see the selection without running anything:

```sh
axle affected --files
```

```
Comparing with main: 2 files changed in 1 package, which 1 other depends on.

@acme/ui#test  every test, since packages/ui/README.md changed, and none of its test files import it, directly or through other files

@acme/web#test  1 test file the change reaches
  apps/web/src/button.test.tsx
```

And to ask about one file:

```sh
axle why affected apps/web/src/button.test.tsx
```

```
apps/web/src/button.test.tsx is affected because packages/ui/src/button.ts changed, and it imports it:

  apps/web/src/button.test.tsx → @acme/ui → packages/ui/src/button.ts
```

`axle run --dry` adds a `Tests:` line to each task that names files, saying how many test files it gets or why it runs every test, and `--dry=json` adds a `selection` object.

### Settings

| Key                 | Meaning                                                                                                                        |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `arguments`         | may hold `{changedFiles}` and `{testFiles}`, each as a whole argument                                                          |
| `fallbackArguments` | the arguments used instead of `arguments` when Axle can't name the files; without it, `arguments` without the two placeholders |
| `testFiles`         | globs of the task's test files, relative to its project, with `!` to leave files out; by default the patterns below            |

The default test files are `**/*.{test,spec}.{js,jsx,mjs,cjs,ts,tsx,mts,cts}` and `**/__tests__/**/*.{js,jsx,mjs,cjs,ts,tsx,mts,cts}`, the defaults Vitest and Jest share.

### The commands

| Command                                 | What it does                                                                        |
| --------------------------------------- | ----------------------------------------------------------------------------------- |
| `axle run <task> --affected`            | passes each task that names files the files of the change                           |
| `axle watch <task>`                     | passes them the files of each change it sees                                        |
| `axle affected --files [--task <name>]` | lists the test files each affected task would get, `test` by default, with `--json` |
| `axle why affected <file>`              | explains how a file reaches the change through its imports, or that it doesn't      |

## Rules

### The placeholders

- `{changedFiles}` stands for the changed files the task reads: those in its package and in the packages it depends on, or, when the task declares [`inputs`](05-configuration.md#inputs), those its inputs match.
- `{testFiles}` stands for the task's test files that reach one of those files through their imports, in the task's own package. Tests in other packages belong to their own package's task.
- Each must be a whole argument, and expands to one argument per file. Paths are relative to the task's folder, where its command runs, with `/` between folders on every system, such as `src/button.test.tsx` or `../../packages/ui/src/button.ts`.
- Without `--affected` or `axle watch`, nothing is compared, so the task runs with its fallback.

### Following imports

- Axle reads the imports of every JavaScript and TypeScript file with the same scanner, and the same kept results in `.axle/imports.json`, as `scanImports` and `axle boundaries`.
- A relative import is resolved to a file the way bundlers do: the path as written, then a TypeScript source for a `.js`, `.jsx`, `.mjs` or `.cjs` path, then each extension, then an `index` file in the folder. A query such as `?raw` is ignored. An import of a file Axle doesn't scan, such as `./data.json` or `./button.css`, still counts.
- An import of a workspace package, with or without a subpath, reaches every file of that package, and through them whatever they import. A package may be used from its source or its build output; counting all of it is right either way.
- A test file reaches itself, so a changed test is selected.

### When every test runs

Narrowing is only safe when every change is accounted for. A task that names files runs with its fallback, its whole suite, when:

| Case                                                                                                         | Why                                                                                                |
| ------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------- |
| nothing was compared: no `--affected`, and not a later round of `axle watch`                                 | there are no files to name                                                                         |
| a file outside every package changed, or the history is too short                                            | Axle can't tell what the change reaches                                                            |
| the dependencies the package uses changed in the lockfile                                                    | a dependency's code isn't in the repository                                                        |
| a changed file it reads reaches none of its test files                                                       | it may be a config or setup file, or reached by an import Axle can't resolve, such as a path alias |
| none of the changed files are among the files it reads, but it runs anyway, because a task it waits for runs | the change reaches it through that task                                                            |
| `{changedFiles}` would include a deleted file                                                                | the runner can't be given a file that's gone                                                       |
| the list of files is longer than 8,000 characters                                                            | it wouldn't fit on a Windows command line                                                          |
| it's a task of the repository's root                                                                         | its files are every package's files                                                                |

The fourth case covers most surprises: a changed `vitest.config.ts` or `setupTests.ts` reaches no test through imports, so every test runs, as it should.

When nothing the task reads changed, `--affected` already skips it, with or without placeholders, as [task-level affected](05-configuration.md#task-level-affected) says.

### The cache

- The placeholders are expanded before hashing, so the task's hash includes the files it's given. A run given one selection is never restored for another, and a run that falls back has the same hash as a plain run of the whole suite, so the two share a cache entry.
- Expanded arguments are shown in `--dry` and in the run's output, like any argument.

### `axle watch`

Each round after the first expands the placeholders with the files of that change, so saving one file reruns the tests that reach it. A lockfile among them counts as a change to everything. A task whose expanded arguments are the same as last time, and whose inputs didn't change, isn't run again.

## How plugins opt in

The official Vitest and Jest plugins set these keys on the `test` tasks they add, and the repository's `axle.toml` can override each of them as usual:

- **Vitest:** `command = "vitest run"` and `arguments = ["{testFiles}"]`. `vitest run` takes the paths as filters and runs only those files; its fallback is `vitest run` alone.
- **Jest:** `command = "jest"`, `arguments = ["--runTestsByPath", "{testFiles}"]` and `fallbackArguments = []`. `--runTestsByPath` takes the paths exactly rather than as patterns.
- Both list their config files in the plugin's `watch`, as they already do for their answers to be refreshed.

Neither plugin reads `test.include` or `testMatch`, since that means running the config; both rely on the default test files, which are those runners' own defaults, and a package with other patterns sets `testFiles` in its `axle.toml`.

`{testFiles}` is the default for the plugins rather than `{changedFiles}` with `vitest related` or `--findRelatedTests`, because it works when a dependency is used through its build output, which the runner's own module graph can't trace back to the source that changed. A repository that wants the runner's finer selection writes the `related` form above.

## Code

- **`axle-config`:** `fallbackArguments` and `testFiles` on tasks, checks that a placeholder is a whole argument and that the fallback has none, and the schema.
- **`axle-paths`:** `seen_from`, a path as seen from a folder.
- **`axle-engine`:** `impact`, which scans the imports, resolves them to files and packages, and works out which files reach each changed file; `trace` for `axle why affected <file>`; `watched`, the change a round of `axle watch` sees.
- **`axle-task-graph`:** `Impact` on the `Request`, the selection for each task, the expansion of the placeholders into its arguments, and `Task::selection` saying what was chosen or why every test runs.
- **`axle-cli`:** scanning only when a planned task names files, the `Tests:` line and `selection` in `--dry`, `axle affected --files`, `axle why affected <file>`, and the files of each round in `axle watch`.

```rust
// axle-task-graph
pub struct Impact { pub changed: Changed, pub reaches: BTreeMap<String, BTreeSet<RelativePath>>, pub missing: BTreeSet<RelativePath> }
pub enum Selection { Files { changed: Vec<RelativePath>, tests: Vec<Test>, deleted: Vec<RelativePath> }, All(All) }
pub enum All { NotCompared, Root, Everything, Lockfile, NothingRead, Untraced(RelativePath), Deleted(RelativePath), TooLong(usize) }
pub fn plan_tests(workspace: &Workspace, config: &Config, request: &Request) -> Result<Plan, Error>

// axle-engine
pub fn impact(workspace: &Workspace, changed: Changed) -> Impact
pub fn trace(workspace: &Workspace, changed: &Changed, file: &str) -> Option<Vec<String>>
pub fn watched(workspace: &Workspace, files: &[String]) -> Changed
```

The plan is made once as usual. Only when one of its tasks names files does Axle scan the imports and plan again with the impact, so a repository without placeholders pays nothing. `plan_tests` works out a selection for every task, named files or not, for `axle affected --files`.

No new crates.

## Tests

- **Selection:** in `axle-task-graph`, each case of the table above, paths from the task's folder, `fallbackArguments`, custom `testFiles`, and tasks that don't name files.
- **Imports:** in `axle-engine`, relative imports with extensions, compiled extensions and index files, queries, imported JSON, package imports with subpaths, deleted files, tracing a file to a change, and a watched lockfile.
- **The command:** the `test-impact` fixture, committed into a fresh Git repository, where a change in `packages/ui` reaches a test in `apps/web` through `@acme/ui`: the arguments each task runs with, a README change that runs every test, a selection hashed apart from the full run, `axle affected --files` as text and JSON, `axle why affected` for a reached and an unreached file, and `axle watch` passing the test files of a change.
- **Settings:** each new key read, and the mistakes for a placeholder inside an argument, a placeholder in the fallback, and a bad test file pattern.

## Shards

- `axle run --shard <index>/<count>` keeps one CI job's share of the plan. The requested tasks, those named, filtered and affected, are sorted by name and dealt out in turn, so the jobs agree without talking to each other. Each job keeps the tasks its share waits for.
- A requested task with `split = true` and `{testFiles}` in its `arguments` runs in every job instead. Its test files, all of them or those `--affected` selected, are sorted by size, largest first, and each goes to the job with the least so far, so the jobs finish at about the same time. Each job's files take the place of the selection, so `{testFiles}`, the hash and `--dry` work as for any selection.
- A job with no files for a split task drops it, and a task that waits for it no longer does there, since it has nothing to run in that job.

## Out of scope

- Resolving `paths` from `tsconfig.json` and other aliases. An import Axle can't resolve makes the change it hides reach no test, which runs every test, so the answer stays right, only slower.
- Following imports in languages other than JavaScript and TypeScript. A plugin's tasks can name files and run with their fallback until they can.
- Splitting a long list over several runs of the command on one machine.
- Recording which tests read which files while they run, as `vitest --recordDependencies` does.

## Decisions

1. **Placeholders in `arguments`, not a mode of their own.** Every test runner takes files as arguments, so a list of paths is the one interface they share, and the placeholders work with any command, configured or a `package.json` script, through the package manager or not. A setting such as `affectedTests = true` would have had to know each runner's flags.
2. **Two placeholders.** `{testFiles}` lets Axle choose, which works across packages and with any runner; `{changedFiles}` lets a runner with a better module graph choose, which works within one package. A repository picks per task.
3. **`fallbackArguments` says how to run everything.** Leaving out the placeholder is enough for `vitest run {testFiles}` and `jest {testFiles}`, but `vitest related` with no files runs nothing and `--findRelatedTests` with none is an error, so falling back needs its own arguments for those forms.
4. **Every change must reach a test, or every test runs.** A changed file no test imports may be a config file, a setup file, or reached through an alias or a dynamic import Axle can't see. Skipping its tests would make a wrong answer possible, and a wrong answer from `--affected` is worse than a slow one, as [affected projects](03-affected-projects.md#decisions) settled. The cost is that a change to an untested file runs the package's whole suite, as it does without placeholders.
5. **A package import reaches the whole package.** Following `@acme/ui` into the file its `exports` names would miss a package used through its build output, and its `package.json` and config files. Counting the whole package can select a few tests too many, never too few, and the runner's own `related` mode can narrow further.
6. **Paths are relative to the task's folder.** That's where the command runs and where runners resolve paths from, so `vitest run src/a.test.ts` and `jest --runTestsByPath src/a.test.ts` work without knowing where the repository's root is.
7. **One limit of 8,000 characters on every system.** `cmd.exe`, which runs scripts on Windows, takes at most 8,191 characters, and Linux and macOS take far more. One limit makes a selection, its hash and its cache entry the same everywhere, and a change that reaches that many tests gains little from naming them.
8. **The expanded arguments are hashed.** The arguments are part of a task's hash already, so expanding before hashing needs nothing new, and a narrowed run can never be restored as a full one or the other way round.
9. **Imports are scanned only when a task names files.** A repository that doesn't use the placeholders plans as fast as before.
10. **Shares come from the commit, not from timings.** Each job must reach the same shares on its own, so they can only depend on what every checkout of the commit has. File size stands in for how long a test file takes; timings from earlier runs would balance better but differ between machines and need somewhere shared to live.
