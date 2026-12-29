# Design: workspace discovery

Axle reads a JavaScript or TypeScript monorepo without any configuration and lists its packages, their scripts and how they depend on each other. Everything later, from the task graph to the cache, starts from this.

## What the user sees

```sh
axle list
```

```
Axle found 2 packages in /home/me/fixture.
The monorepo is managed with pnpm.

@fixture/web
  Folder:      apps/web
  Scripts:     build, test
  Depends on:  @fixture/ui

@fixture/ui
  Folder:      packages/ui
  Scripts:     build
  Depends on:  no other package here

Scripts are the commands in a package's package.json that you can run, like build or test.
Depends on lists the packages in this repository that a package uses, so they have to be built before it.
```

`axle list --json` prints the same thing for tools and the VS Code extension:

```json
{
    "packageManager": "pnpm",
    "packages": [
        {
            "name": "@fixture/web",
            "path": "apps/web",
            "scripts": ["build", "test"],
            "dependencies": ["@fixture/ui"]
        },
        { "name": "@fixture/ui", "path": "packages/ui", "scripts": ["build"], "dependencies": [] }
    ]
}
```

Later designs add to this: a `formatVersion` at the top, and each package's `kind`, `tags` and `tasks` ([foundations](foundations.md#json-output) and the [editor extensions](07-editor-extensions.md)). Each fixture's `expected.json` holds the whole output, so the tests compare the two directly.

Every line is meant to be read by someone who has never seen Axle: each package gets its own block with plain labels, nothing is left blank, the last two lines explain the terms, and the package manager is named the way its makers write it (pnpm, npm, Yarn, Bun, nub, aube).

In a terminal, package names are bold, labels and the explanation lines are dimmed, and `error` and `warning` are red and yellow and `hint` is bold, with a ✗, ⚠ or → in front. Colours and symbols are left out when the output goes to a file or another program, when `NO_COLOR` is set, and always for `--json`; `CLICOLOR_FORCE=1` turns them on anyway. The `anstream` and `anstyle` crates handle this, including older Windows consoles.

On an error, `axle list` prints one sentence naming the file, line and column and what is wrong, then a `hint:` line that says what to do, and exits with code 1:

```
error: packages/bad/package.json has a mistake at line 5, column 1: the file ends too early, so a closing } or ] is probably missing
hint: Fix the mistake at that spot, then run axle again.
```

`axle list --json` prints `{ "error": { "file", "line", "column", "code", "message", "hint" } }` instead, where `code` is the name of the message's page, `message` is that same sentence, `hint` is the line under it, with `line` and `column` set to `null` when the error has no position, and `file` set to `null` when the current folder itself can't be read. `file` is relative to the workspace root, or to the starting folder for a file read while looking for the root.

Warnings go to standard error in both modes, so `--json` output stays the same shape.

## Rules

### Finding the root

Starting from the current folder and walking up, the root is the first folder that has a `pnpm-workspace.yaml`, or a `package.json` with a `workspaces` field. If none is found, the nearest folder with a `package.json` is a [single-package repository](02-task-graph-and-runner.md#single-package-repositories). A repository whose projects all come from plugins or `projects` has no `package.json`, so the outermost folder with an `axle.toml`, up to the folder with `.git`, is its root; it also wins over a nearer `package.json` below it, such as a tool's folder in a Go repository. Without either, Axle says so.

### Finding the package manager

1. The `devEngines.packageManager` field of the root `package.json`, a `{ "name": "pnpm" }` object or a list of them, then its `packageManager` field, for example `"yarn@4.19.0"`. The first name Axle knows wins.
2. Otherwise the lockfile: `pnpm-lock.yaml` means pnpm, `bun.lock` or `bun.lockb` means Bun, `yarn.lock` means Yarn and `package-lock.json` means npm.
3. Otherwise pnpm when the workspace comes from `pnpm-workspace.yaml`, and npm when it comes from `package.json`.

If there's more than one lockfile, Axle uses the first in that order and warns which ones it ignored.

### Finding the packages

- The globs come from the `packages` list in `aube-workspace.yaml` (aube) or `pnpm-workspace.yaml` (pnpm), or from the `workspaces` field of `package.json`, which is either a list or an object with a `packages` list (npm, Yarn and Bun).
- A glob starting with `!` excludes folders. `*` matches one folder level and `**` any number.
- A folder is a package when it matches and contains a `package.json`.
- The walk respects `.gitignore` and always skips `node_modules` and `.git`. Other hidden folders, such as `.config`, are searched like any other folder.
- Packages are listed in order of their path, compared folder by folder, with `/` as the separator on every system.
- The walk runs on all CPU cores and only enters folders a pattern can reach, so `apps/*` never looks inside `docs/` or deeper than `apps/web`, and large repositories stay fast.
- A folder the walk can't read is a warning that names it, not an error, so an unrelated locked folder never stops discovery.

### Reading a package

- **name:** required. A package without one is an error that names the file.
- **scripts:** the script names in the order `package.json` lists them. A package without scripts has an empty list.
- **dependencies:** the workspace packages it depends on, from `dependencies`, `devDependencies`, `optionalDependencies` and `peerDependencies`, in that order and without repeats. Versions don't matter here (`workspace:*`, `*` and `^1.0.0` all count), and packages from the registry are left out.

### Errors

| Problem                                     | Message names                                      |
| ------------------------------------------- | -------------------------------------------------- |
| A `package.json` or YAML file doesn't parse | the file, line and column, and the parser's reason |
| A file or folder can't be read              | the file and the system's reason                   |
| The patterns are too complex to combine     | the file and the reason                            |
| A workspace pattern isn't a valid glob      | the file and the pattern                           |
| A package has no `name`                     | the file                                           |
| Two packages share a name                   | the name and both paths                            |
| No `package.json` or `axle.toml` found      | the folder Axle started from                       |

A glob that matches nothing isn't an error; `axle list` warns about it.

## Code

Discovery is split into small crates: `axle-paths` (the `RelativePath` type), `axle-package-manager` (choosing the package manager), `axle-globwalk` (the parallel walk and pattern matching) and `axle-repository` (finding the root, reading the manifests and resolving dependencies, through `discover`). `axle-ui` prints colours and messages, and `axle-cli` only reads arguments and prints.

```rust
pub struct Workspace {
    pub root: PathBuf,
    pub package_manager: PackageManager,
    pub packages: Vec<Package>,
    pub warnings: Vec<Warning>,
}

pub enum PackageManager { Npm, Pnpm, Yarn, Bun, Nub, Aube }

pub struct Package {
    pub name: String,
    pub path: RelativePath,
    pub scripts: Vec<String>,
    pub dependencies: Vec<String>,
}

pub enum Warning {
    IgnoredLockfiles { used: &'static str, ignored: Vec<&'static str> },
    UnmatchedGlob { file: &'static str, pattern: String },
    UnreadableFolder(Unreadable),
}

pub fn discover(start: &Path) -> Result<Workspace, Error>
```

Later designs add fields to these types, such as a package's kind and tags; the sketch shows what discovery itself needs.

`Error` is one enum with a variant per row of the error table, each carrying what its message needs. It gives the `file`, the `location` when there is one, a one-line message through `Display`, and a `hint` that says what to do.

Crates, each at its latest version and checked by `cargo deny`:

- `serde` and `serde_json` with `preserve_order`, so scripts keep their order.
- `serde-saphyr` for `pnpm-workspace.yaml`: maintained, and its errors carry a line and column.
- `ignore` for walking folders while respecting `.gitignore`, and `globset` for matching the workspace globs.

## Tests

- **Fixtures:** `tests/fixtures/` holds one small monorepo per case, each with an `expected.json`. They cover pnpm with an excluded folder, npm with nested globs, Yarn with the object form and a package without scripts, Bun and a broken `package.json`. `crates/axle-repository/tests/fixtures.rs` checks every `expected.json` against its files.
- **The command:** `crates/axle-cli/tests/list.rs` runs `axle list --json` in every fixture and compares the output with its `expected.json`. For a broken fixture it checks the exit code and that `error.file` matches. It also checks the text output, the error and hint lines, and when colours are used.
- **The rules:** each crate tests its own part. `axle-paths` and `axle-package-manager` have unit tests; `crates/axle-package-manager/tests/detect.rs` covers how the package manager is chosen and several lockfiles; `crates/axle-globwalk/tests/walk.rs` covers `*` against `**`, excluded, ignored and hidden folders, patterns that match nothing and the order; `crates/axle-repository/tests/discover.rs` covers walking up from a nested folder, `devEngines`, duplicate and missing names, broken JSON and YAML, and dependency order.
- **Speed:** a test generates a workspace with 1,000 packages in a temporary folder and checks that discovery takes under 100 ms. A second one checks that `axle --version` takes under 20 ms, including the time the system takes to start it. Both only run in a release build: `cargo test -p axle-benchmarks -p axle-cli --release --test speed -- --test-threads=1`.

## Out of scope

Running tasks, the task graph, hashing, `axle.toml` and other ecosystems have their own designs. Discovery only reads files; it never runs a package manager.

## Decisions

- **YAML parser.** `serde_yaml` is no longer maintained. Axle uses `serde-saphyr`, which is maintained and reports precise error positions.
- **Yarn's `nohoist` and pnpm's `catalog:` versions.** Neither changes which packages exist, so both are ignored.
