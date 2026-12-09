# Design: generators and migrations

A monorepo stays easy to work in when every package starts the same way and the shared files keep up with the graph. Axle lets a repository create packages and files from its own templates, keeps generated files such as TypeScript project references in step, brings other repositories in with their history, writes a CI workflow, and upgrades `axle.toml` when Axle changes it.

## What the user sees

### Generating

```sh
axle generate
axle generate package ui-kit
axle generate component --set name=Button --set package=ui-kit
axle generate ci --set provider=github
```

- `axle generate` with no name lists every generator: the built-in ones, the repository's own and those plugins ship, each with its description.
- `axle generate package <name>` creates a package in the first folder the workspace lists, such as `packages/<name>`, or in `--folder`. It has a `package.json` with the name, a `build` script and a source file, in TypeScript when the repository uses TypeScript, and builds straight away once the package manager has linked it. Axle prints the install command to run next. `--with library` copies the `library` template's package instead, built with tsdown and tested with Vitest.
- `axle generate app <name> --with <framework>` runs a framework's own tool, under the same names as the `axle create` templates, or copies the `express` template's API, and links the app to the config packages.
- `axle generate move <package> --folder <folder>` moves a package and rewrites the paths that point into it or out of it: tsconfig paths, references and `extends`, `file:` dependencies, `axle.toml` paths and relative imports. `axle generate remove <package>` deletes one that no package depends on, the error `package-has-dependents` otherwise, and takes it out of tsconfig references and paths.
- A repository's own generators are folders listed under `[generators.<name>]` in the root `axle.toml`:

```toml
[generators.component]
path = "tools/generators/component"
```

- A generator folder holds `generator.toml`, which describes it and its variables, and `files/`, the templates. Paths and contents may use placeholders such as `{{ name }}` or `{{ kebab(name) }}`, with the filters `kebab`, `camel`, `pascal`, `snake`, `upper` and `lower`. `destination` in `generator.toml` says where the files go, such as `{{ folder(package) }}/src/components`, where `folder` turns a package's name into its folder, and `--folder` puts them somewhere else.

```toml
description = "A React component with a test"
destination = "{{ folder(package) }}/src/components"

[variables.name]
prompt = "The component's name"
pattern = "^[A-Z][A-Za-z0-9]*$"

[variables.package]
prompt = "Which package"
choices = "packages"
```

- Instead of `files/`, a generator may have `generator.ts`, or `.js` or `.mjs`, whose default export receives the variables and the repository's projects and returns the files to write. Axle runs it with Node, so it can compute anything the templates can't.
- A plugin ships generators the same way: `generators = "generators"` in its `axle-plugin.toml` names a folder with one generator per subfolder, listed as `<plugin>:<generator>`.
- Variables come from `--set name=value`. In a terminal, Axle asks for the rest, offering `choices` such as `packages` (every package's name but the config packages', narrowed by `uses` to the packages that depend on one of its names) as a list; elsewhere a missing variable is the error `generator-variable-missing`.
- Each variable has a `kind`: `text`, `choice`, `choices`, any number of its choices joined by commas, or `yes-no`, `true` or `false`. Left out, it's `choice` with `choices` and `text` without. `choices` and `yes-no` variables never go missing; they fall back to their default, or nothing, or `false`.
- `help`, `group` and `advanced` only lay a variable out: a line under its question, the heading it goes under, and whether the editors' form folds it away. `when` asks a variable only when earlier ones have one of the values it lists; one that isn't asked takes the value it would have if left out, and isn't checked.
- The editors show every generator in one Generate form, the `form` package, which `axle generate --html` prints as one page. The page draws each variable by its kind, previews the files with `--dry-run --json` as it's filled in, and shows the matching command. It never runs anything itself: it asks its host, the editor, which runs `axle generate` with the arguments it was given and answers with the JSON.
- Generating never overwrites: a file that's already there is the error `generated-file-exists`, and nothing is written. `--dry-run` shows the files as a diff.
- `axle generate ci` is a built-in generator whose `provider` is `github`, `gitlab` or `bitbucket`. It writes a workflow that installs with the repository's package manager, keeps Axle's local cache between runs, fetches the whole history and compares with the branch a pull request goes into, or the commit before a push, and runs the affected packages' `build`, `test` and `lint`, those of them the repository has, or the `tasks` given. With `jobs` above 1, it splits the run over that many parallel jobs, each with its own `AXLE_SHARD` and cache. With a remote cache in `axle.toml`, it passes its secrets from the service's own, and says which to add.

### Keeping files in step

```sh
axle sync
axle sync --check
```

- `axle sync` updates files that follow from the graph. With `typescriptReferences = true` under `[sync]`, each package's `tsconfig.json` gets `references` to the packages it depends on that have one, and a root `tsconfig.json` that already has `references` lists every package with one. Everything else in those files stays as it is, comments included.
- `axle sync --check` changes nothing and fails with `sync-out-of-date`, listing the files, when any is out of date, for CI.

### Importing a repository

```sh
axle import https://github.com/acme/billing.git packages/billing
axle import ../billing packages/billing --branch develop
```

- `axle import <repository> <folder>` brings another Git repository into the folder, keeping its history: each of its commits stays reachable, and `git log -- <folder>` shows them. It's one merge commit on top of the current branch.
- The working tree must be clean, and the folder must not exist yet. Axle then says whether the folder is in the workspace, and which install command to run.

### Migrating

```sh
axle migrate
axle migrate --dry-run
axle migrate --check
axle migrate --upgrade
```

- `axle migrate` finds every change Axle's own settings need since they were written, applies it to each `axle.toml` and preset in the repository, and lists what it changed, one line each. Running it again changes nothing.
- The first migration: at the root, `env` becomes `globalEnv` and `passThroughEnv` becomes `globalPassThroughEnv`, matching `globalInputs` and leaving `env` and `passThroughEnv` to tasks. The old keys are a mistake whose hint says to run `axle migrate`.
- A plugin that can `migrate` gets its own settings from `[plugins.<name>]` and answers with the new ones and a line for each change, which Axle writes back the same way.
- `--check` changes nothing and fails with `migration-needed` when any migration would change something.
- `--upgrade` also asks each plugin that can `upgrade` for the files that move the projects using its tool to the version it supports: new versions in `package.json`, and the code and settings that version reads differently, as a codemod would change them. The plugin's own version decides the tool's version, so updating a plugin and running `axle migrate --upgrade` is how a repository moves to a new major version. The settings are migrated and written first, since plugins read the files from disk, and the plugins' files go through the same `--dry-run` and `--check`. Axle installs nothing; it says to install when a `package.json` changed. Two plugins that change the same file fail with `upgrade-files-conflict` before anything is written. The Next.js plugin moves apps to Next.js 16.

## How it works

- **One way to write files.** `generate`, `sync`, `migrate` and `generate ci` all plan their changes as `edits::Change`s, show them with `--dry-run`, and write all of them or none, as `axle init` does. JSON is edited in place with `jsonc-parser`'s syntax tree and TOML with `toml_edit`, so formatting and comments stay.
- **Templates are plain text.** A placeholder is `{{ variable }}`, with filters written around it, as in `{{ upper(snake(name)) }}`, or a quoted text such as `{{ "{{" }}`. Anything else between braces stays as it is, so JSX's `style={{ … }}` needs no escaping. A placeholder with no value, or an unknown filter, is an error naming the file and line, so a typo never reaches the repository. File names ending in `.template` lose that ending, so templates such as `package.json.template` don't confuse the tools that read the generator's own folder.
- **Script generators run in a child process.** Axle runs `node` with a small runner that imports the generator and prints its answer as JSON, with the variables on standard input. It runs from the generator's folder with a time limit of 30 seconds, and its standard error is shown if it fails, as `generator-failed`.
- **Import uses plain Git.** Axle fetches the other repository's branch, merges it with `--allow-unrelated-histories` using the `ours` strategy without committing, reads its tree into the folder with `git read-tree --prefix`, and commits. No extra tool is needed, and the merge keeps the imported history reachable.
- **Migrations are code.** Each is a function in `axle-migrate` that looks for an old shape in a TOML document and rewrites it, with a short description. They run in order, and each is safe to run twice.

## Code

- **`axle-generate`:** generator folders, `generator.toml`, placeholders and filters, and script generators.
- **`axle-migrate`:** the migrations, and reading and writing plugins' settings.
- **`axle-config`:** `[generators]`, `[sync]`, `globalEnv` and `globalPassThroughEnv`.
- **`axle-plugin`:** `generators` in the manifest, and the `migrate` and `upgrade` requests.
- **`axle-engine`:** the built-in `package`, `app`, `ci`, `move` and `remove` generators, planning `axle sync` and `axle migrate` over every `axle.toml` and preset, and `axle import`.
- **`axle-cli`:** `axle generate`, `axle sync`, `axle import` and `axle migrate`, with prompts in a terminal, and the Generate form page.
- **`form`:** the Generate form, in plain JavaScript and CSS.
- **Website:** a page for each command, a guide to writing generators, and the keys.

## Tests

- **Templates:** placeholders and filters, paths, a missing variable, an unknown filter, `.template` names.
- **Generators:** a fixture repository's generator and a plugin's write the expected files; a script generator's answer is written, and one that fails or takes too long is reported; nothing is overwritten.
- **`package`:** in the npm, pnpm, Yarn and Bun fixtures, the new package is in the workspace, and after linking, `axle run build --filter <name>` passes.
- **`ci`:** each provider's workflow, on one job and on three, matches a stored copy and parses as YAML.
- **`sync`:** references are added and removed as dependencies change, comments stay, and `--check` fails until `axle sync` runs.
- **`import`:** the history of the imported repository is reachable and its files are in the folder; a dirty tree or an existing folder is refused.
- **`migrate`:** a fixture with `env` at the root is carried across, passes `axle list` afterwards, and a second run changes nothing; a plugin's settings are migrated.

## Out of scope

- Generators that change existing files, such as adding an export to an index. A script generator can return a whole new version of a file it read, which covers most cases.
- `axle import` from other version control systems.

## Decisions

1. **`globalEnv` and `globalPassThroughEnv`.** The root's `env` and `passThroughEnv` meant something different from the same keys in a task, while `globalInputs` already said "global". It is a breaking change, and it gives `axle migrate` a real migration to carry.
2. **Templates in plain files, with an escape hatch in TypeScript.** Most generators are a few files with names filled in, which anyone can edit without learning an API. Script generators cover the rest with the language the repository already uses.
3. **Plugin generators are folders, not protocol calls.** A folder of templates needs no running process, so a plugin in any language can ship generators.
4. **Creating never overwrites.** A generator that creates files stops at one that's already there. Changing existing files is the job of `migrate`, `sync`, `move` and `remove`, where the change is shown and repeatable.
5. **Import is one merge commit.** It keeps the imported history reachable without rewriting it, and needs only Git.
6. **Filters are written as calls.** The first draft wrote them after `|`, as in `{{ name | kebab }}`, but Windows doesn't allow `|` in file names, and template names need filters most. `{{ kebab(name) }}` works in every file name and reads as well.
7. **`ci` is a generator, not a command of its own.** Its provider and tasks are variables, given with `--set` or asked for in a terminal, so it lists, asks, refuses to overwrite and shows a dry run like every other generator.
8. **`move` and `remove` are generators too, and the only ones that change existing files.** They list, ask and show a dry run like the rest, and moving a package by hand means finding every path that points into it, which is the work a tool should do. `remove` refuses while anything depends on the package, rather than editing the dependents' code.
