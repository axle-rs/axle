# Design: affected projects

Axle works out which packages a change touches, so a pull request only builds and tests those. It builds on the packages from [workspace discovery](01-workspace-discovery.md) and the graph from the [task graph and runner](02-task-graph-and-runner.md).

## What the user sees

```sh
axle run test --affected
```

```
Comparing with main: 3 files changed in 1 package, which 2 others depend on.
Running test in 3 packages with pnpm, up to 16 tasks at once.

@acme/ui#test   > vitest run
...
```

To see what counts as affected without running anything:

```sh
axle affected
```

```
Comparing with main: 3 files changed in 1 package, which 2 others depend on.

@acme/ui    changed
@acme/web   depends on @acme/ui
@acme/docs  depends on @acme/ui
```

And to ask why one package is in the list:

```sh
axle why affected @acme/web
```

```
@acme/web is affected because @acme/ui changed, and @acme/web depends on it:

  @acme/web → @acme/ui

Changed in @acme/ui:
  packages/ui/src/button.tsx
  packages/ui/src/button.test.tsx
  packages/ui/package.json
```

### The commands

| Command                                | What it does                                                                           |
| -------------------------------------- | -------------------------------------------------------------------------------------- |
| `axle run <task> --affected`           | runs the task only in affected packages                                                |
| `axle run <task> --filter '[main]'`    | runs it in packages changed since `main`, without their dependents                     |
| `axle run <task> --filter '...[main]'` | the same, with the packages that depend on them                                        |
| `axle affected [--json]`               | lists the affected packages and why each one is in the list                            |
| `axle why affected <package>`          | explains in plain language why a package is affected, or why it isn't                  |
| `axle affected --exit-code`            | exits with 1 when a package is affected, for [CI scripts](15-docker-and-ci-helpers.md) |
| `--base <ref>`, `--head <ref>`         | compare other references; they work with all of the above                              |

## Rules

### What is compared

- By default Axle compares the point where the current branch left the base, the merge base, with the working tree. Committed, staged, unstaged and untracked files all count, so `--affected` gives the same answer before and after a commit.
- `--head <ref>` compares the merge base with that commit instead, and ignores the working tree. CI uses it to compare two commits exactly.
- The base comes from `--base`, then `AXLE_SCM_BASE`, then, in a pull request, the branch it targets as `origin/<branch>`, from `GITHUB_BASE_REF`, `CI_MERGE_REQUEST_TARGET_BRANCH_NAME`, `BITBUCKET_PR_DESTINATION_BRANCH`, `SYSTEM_PULLREQUEST_TARGETBRANCH` (without its `refs/heads/`) or `BUILDKITE_PULL_REQUEST_BASE_BRANCH`, then the branch `refs/remotes/origin/HEAD` points at and its `origin/` copy, then the first of `main`, `origin/main`, `master` and `origin/master` that exists. `--head` and `AXLE_SCM_HEAD` work the same way for the other end.
- If none of these exists, it is an error that says to pass `--base`.
- Ignored files never count, because Git doesn't report them.

### From files to packages

- A changed file belongs to the package whose folder contains it. With nested packages, the deepest one wins.
- A renamed file counts at both its old and its new path, so moving a file between packages affects both.
- A file outside every package, such as a root `tsconfig.json`, affects every package. Axle can't know which packages read it, and missing one would give a wrong result. `globalInputs` in [`axle.toml`](05-configuration.md#inputs) says which root files matter.
- The files of a package that was deleted are outside every package, so deleting a package affects every package.
- **Dependents:** every package that depends on an affected package, directly or through others, is affected too. `--filter '[main]'` leaves dependents out; `--affected` and `...[main]` include them.

### Lockfiles

- A changed lockfile affects only the packages whose resolved dependencies changed: Axle reads the lockfile at the base and at the head, works out every package version each workspace package uses, directly and through other packages, and compares the two sets.
- This works for `pnpm-lock.yaml`, `package-lock.json`, `yarn.lock` (Yarn 1 and Yarn 2 and later) and `bun.lock`. Bun's older binary `bun.lockb` can't be read, so a change to it affects every package.
- If a lockfile can't be read at either end, for example because it is in a newer format, every package is affected, and Axle warns and says why.

### When Git can't answer

- In a shallow clone that doesn't reach the merge base, every package is affected, and Axle warns that the history is too short and how to fetch more, such as `fetch-depth: 0` on GitHub Actions.
- Outside a Git repository, or without Git installed, `--affected`, `axle affected` and Git ranges in filters are errors that say so. Everything else works without Git.

### Running affected tasks

- `--affected` narrows the packages the filters select to the affected ones. With no filters, it selects every affected package.
- As with any filter, the dependencies of a selected task still run, even in packages that aren't affected, unless `--only` is given. Their results usually come from the [cache](04-local-cache.md).
- If no package is affected, the run does nothing, says so and exits with 0.
- `--affected` and Git ranges work with `--dry`, `--json` and `axle graph` too.

### Git ranges in filters

| Selector         | Selects                                                              |
| ---------------- | -------------------------------------------------------------------- |
| `[main]`         | packages changed since `main`, compared with the working tree        |
| `[main...v2]`    | packages changed between the merge base of `main` and `v2`, and `v2` |
| `...[main]`      | those packages and the packages that depend on them                  |
| `[main]...`      | those packages and the packages they depend on                       |
| `./apps/*[main]` | packages in `apps` that changed since `main`                         |
| `!...[main]`     | everything except the changed packages and their dependents          |

### Output

- The first line of `axle run --affected` and `axle affected` says what was compared and how much changed, so a surprising result is easy to check.
- `axle affected --json` prints:

```json
{
    "base": "main",
    "head": null,
    "packages": [
        { "name": "@acme/ui", "path": "packages/ui", "reason": "changed" },
        { "name": "@acme/web", "path": "apps/web", "reason": "dependent", "through": "@acme/ui" }
    ],
    "warnings": []
}
```

`reason` is `changed`, `dependent`, `lockfile` or `everything`, and a `warnings` list says why when everything counts as changed.

- `axle why affected` names the changed files, or the first 10 and how many more, and the chain of dependencies. For a package that isn't affected, it says so and what was compared.

### Errors and warnings

| Problem                              | Kind    | Message names                          |
| ------------------------------------ | ------- | -------------------------------------- |
| Not inside a Git repository          | error   | the folder                             |
| Git isn't installed                  | error   | how to install it                      |
| The base or head doesn't exist       | error   | the reference and where it came from   |
| No default base exists               | error   | the names tried, and `--base`          |
| The history is too short             | warning | the base, and how to fetch more        |
| A lockfile can't be read at one end  | warning | the file, the reference and the reason |
| `axle why affected` names no package | error   | the name, and the closest package name |
| Git fails for another reason         | error   | the command and what Git printed       |

Each gets a hint and a page under Messages.

## Code

- **`axle-scm`** runs Git and returns the changed paths, relative to the repository root. It starts Git through its command line, which follows the user's Git settings, sparse checkouts and file system monitors, and works the same wherever Git works.
- **`axle-lockfiles`** reads the four lockfile formats into one shape, from which it works out the package versions each workspace package uses. The [local cache](04-local-cache.md) needs the same thing for hashing, so one reader serves both.
- **`axle-task-graph`** maps changed files to packages, adds dependents and lockfile changes, and turns Git ranges in filters into selections.
- **`axle-cli`** adds `--affected`, `--base`, `--head`, `axle affected` and `axle why affected`.

```rust
// axle-scm
pub struct Comparison { pub base: Option<Reference>, pub head: Option<Reference> }
pub struct Changes { pub base: String, pub head: Option<String>, pub files: Vec<RelativePath>, pub shallow: bool }
pub fn changes(root: &Path, comparison: &Comparison) -> Result<Changes, Error>
pub fn read_at_base(root: &Path, changes: &Changes, file: &str) -> Result<Option<String>, Error>
pub fn read_at_head(root: &Path, changes: &Changes, file: &str) -> Result<Option<String>, Error>

// axle-lockfiles
pub struct Lockfile { pub uses: Vec<BTreeSet<String>> }
pub fn read(file: &str, text: &str, importers: &[Importer<'_>]) -> Result<Lockfile, Error>

// axle-task-graph
pub struct Changed { pub files: Vec<RelativePath>, pub lockfile: Vec<usize>, pub everything: bool }
pub enum Reason { Changed(Vec<RelativePath>), Lockfile, Everything(Vec<RelativePath>), Dependent { through: usize } }
pub fn affected(workspace: &Workspace, changed: &Changed) -> Vec<Option<Reason>>
pub fn ranges(filters: &[String]) -> Result<Vec<Range>, Error>
```

`axle-cli` asks `axle-scm` for the changes, reads a changed lockfile at both ends with `axle-lockfiles`, and passes the result to `affected`. For Git ranges in filters, it asks `ranges` which ranges the filters name, finds the changed packages for each, and hands them to `plan` with the request.

Git is slow to start on Windows, about 50 ms a command, so Axle runs as few as it can. One `git diff --merge-base <base> --name-only -z --no-renames --relative` finds committed, staged and unstaged changes at once, and `git ls-files --others --exclude-standard -z` finds untracked files. The two run at the same time. Other commands run only when needed: checking that a reference exists when the diff fails, checking for a shallow clone, and `git show` to read the old lockfile when it changed. `-z` keeps unusual file names intact, and `--relative` keeps paths relative to the Axle root when the Git repository starts higher up.

No new crates: Git output and the lockfiles are read with what the workspace already uses, `serde_json` and `serde-saphyr`, plus a small reader for the `yarn.lock` format of Yarn 1, which no maintained crate covers.

## Tests

- **Git histories:** a helper in `axle-test-utils` builds a repository from a script of commits, branches and working-tree changes in a temporary folder. Tests in `axle-scm` cover committed, staged, unstaged and untracked files, renames, deletions, odd file names, a base that doesn't exist, no default base, a shallow clone, `--head`, a repository that starts above the Axle root, and Git missing from `PATH`.
- **Lockfiles:** fixtures in `tests/fixtures/lockfiles/` hold a real lockfile from each package manager before and after a change, made with the package managers themselves. Tests in `axle-lockfiles` check which workspace packages each change reaches: an added, removed and upgraded dependency, a change deep in the tree, and a workspace package that uses another one.
- **The rules:** `axle-task-graph` tests cover nested packages, root files, deleted packages, dependents, every Git range selector and `--affected` with filters.
- **The command:** `axle-cli` tests run `axle affected`, `axle why affected` and `axle run --affected` in scripted histories, and check that running only the affected tasks gives the same result as running everything.
- **Package managers:** the existing package manager tests in CI add a lockfile change for pnpm, npm, Yarn 1, Yarn 4 and Bun.
- **Speed:** `axle affected` in a repository of 1,000 packages with 1,000 changed files takes under 150 ms in a release build on Linux, Git included.

## Out of scope

- Task-level affected, where a task only counts as affected when the change reaches its own inputs, such as a README change that doesn't rerun tests: [configuration](05-configuration.md#task-level-affected), where `axle.toml` says what a task's inputs are. See the decisions below.
- Choosing test files within a package: [test impact](20-test-impact.md).
- Root files that only affect some packages, and dependencies Axle can't see: `globalInputs` and `implicitDependencies` in [configuration](05-configuration.md).
- Other version control systems.

## Decisions

1. **Task-level affected comes with inputs.** Unless `axle.toml` declares inputs, every file in a package is an input of every task in it, so task level and package level give the same answer. Guessing, for example that Markdown never matters, would make wrong results possible, and a wrong answer from `--affected` is worse than a slow one. [Configuration](05-configuration.md#task-level-affected) adds it together with inputs.
2. **Affected reads lockfiles, with a reader of its own.** It is one of the strongest reasons to use `--affected`: without it, every dependency update reruns everything. The cache needs the same reader for hashing, so it isn't extra work. Most of its size comes from Yarn 1's format.
3. **A changed file outside every package affects every package.** It is the only safe default without `axle.toml`. The price is that a root README change reruns everything until the repository lists which root files matter in `globalInputs`.
4. **The default base is found automatically**, from `AXLE_SCM_BASE`, the branch a pull request targets on GitHub Actions, GitLab CI, Bitbucket Pipelines, Azure Pipelines or Buildkite, the branch `origin/HEAD` points at, then `main` or `master` locally or on `origin`. Most repositories and CI setups then need no `--base` at all.
5. **Git through its command line, not a Git library.** It follows the user's Git setup exactly, adds no large dependency, and two commands cost about 100 ms on Windows and a few milliseconds on Linux. A library could avoid starting processes but would have to match Git's handling of ignored files, sparse checkouts and settings, which is where wrong answers would come from.
