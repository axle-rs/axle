# Contributing to Axle

Thanks for wanting to help. Bug reports, ideas, docs fixes and code are all welcome.

By taking part you agree to follow the [code of conduct](CODE_OF_CONDUCT.md). Found a security problem? Please don't open a public issue; see [SECURITY.md](SECURITY.md).

## Setting up

You need Rust (the version in `rust-toolchain.toml` installs itself), Node.js 26 or newer, pnpm and [uv](https://docs.astral.sh/uv/), which runs the Python plugin and its tests. On Windows, Rust also needs the Visual Studio C++ Build Tools. Only the JetBrains plugin needs JDK 25; see [below](#the-jetbrains-plugin). The tests of the Go, .NET, Gradle and Maven plugins need Go, the .NET 11 SDK or a JDK 22 or newer, and are skipped when theirs isn't installed.

```sh
pnpm bootstrap
```

Every command runs from the repository root. They're grouped here in the same order as in `package.json`.

### Setup

| Command          | What it does                                                                        |
| ---------------- | ----------------------------------------------------------------------------------- |
| `pnpm bootstrap` | installs everything: the Rust toolchain, Rust crates, npm packages and the Git hook |
| `pnpm clean`     | deletes every build output, cache and dependency folder, leaving only source code   |
| `pnpm reset`     | `clean`, then `bootstrap`: a fresh start                                            |

`clean` never touches source files, docs or your `.env` files.

### Run

| Command            | What it does                                                             |
| ------------------ | ------------------------------------------------------------------------ |
| `pnpm axle`        | runs the `axle` CLI from source, for example `pnpm axle list`            |
| `pnpm axle:server` | runs the remote cache server from source                                 |
| `pnpm vscode`      | builds the extension and opens a VS Code window with it loaded           |
| `pnpm website`     | runs the website locally at http://localhost:4321, reloading as you edit |

To debug the extension with breakpoints instead, open the repository in VS Code and press F5.

### Build and test

| Command      | What it does                                                                        |
| ------------ | ----------------------------------------------------------------------------------- |
| `pnpm build` | builds the `axle` and `axle-server` binaries, the VS Code extension and the website |
| `pnpm test`  | runs every test: Rust, JavaScript and end-to-end                                    |

### Quality

| Command             | What it does                                                                                                                                                                                   |
| ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm check`        | `format:check`, `lint` and `typecheck` together; the Git hook runs this before every commit                                                                                                    |
| `pnpm format`       | formats everything: oxfmt for TypeScript, JavaScript, JSON, YAML, TOML, CSS, HTML and Markdown, with imports sorted, rustfmt for Rust, and Prettier with its Java plugin for the plugins' Java |
| `pnpm format:check` | checks formatting without changing anything                                                                                                                                                    |
| `pnpm lint`         | lints with oxlint, using type information, and Clippy; any warning fails                                                                                                                       |
| `pnpm typecheck`    | type-checks the TypeScript, the npm launchers' JavaScript with `checkJs`, and the website with `astro check`                                                                                   |
| `pnpm types`        | builds the plugin kit's types and the website's content types, which `pnpm lint` runs first                                                                                                    |

### The JetBrains plugin

The plugin in `editors/jetbrains` is built with Gradle rather than pnpm, so `pnpm build` and `pnpm test` leave it out. It needs JDK 25; Gradle and the IntelliJ Platform download themselves the first time. Build `axle` first, since its tests run it.

| Command (in `editors/jetbrains`) | What it does                         |
| -------------------------------- | ------------------------------------ |
| `./gradlew build`                | builds the plugin and runs its tests |
| `./gradlew test`                 | runs only the tests                  |
| `./gradlew runIde`               | opens an IDE with the plugin loaded  |

On Windows, use `gradlew.bat`.

To find your way around the code, read [docs/architecture.md](docs/architecture.md), and for the tests, [docs/testing.md](docs/testing.md). If you work with an AI coding assistant, it reads [AGENTS.md](AGENTS.md).

## Making a change

1. Fork the repository and create a branch from `main`, named after what it does, for example `fix-cache-key` or `add-python-workspaces`.
2. Make your change. Keep each pull request focused on one thing.
3. Run `pnpm check` and `pnpm test`. The Git hook runs `pnpm check` on every commit anyway.
4. Open a pull request and fill in the template.

For bigger changes, open an issue first so we can agree on the approach before you put in the work.

## Releasing

Maintainers release with `pnpm axle release` and push the tags it makes: `v<version>` for Axle and `editors-v<version>` for the editor extensions, which have a version of their own. The release workflow publishes everything from there. [docs/distribution.md](docs/distribution.md#releases) has the steps and the secrets it needs.

## House rules

- **No comments in code.** Name things clearly instead. Explanations belong in the docs, the pull request or the commit message. That holds for configs too; only lines a tool reads, such as `#!`, `#:schema` and `/// <reference>`, stay.
- **Formatting is automatic.** Run `pnpm format` and don't fight the formatter. The JetBrains plugin's Kotlin is formatted by Spotless with ktfmt: run `./gradlew spotlessApply` in `editors/jetbrains`, and its build fails when a file isn't formatted. Go, Python and C# use gofmt, Ruff and `dotnet format`, which their plugins' `lint` scripts check.
- **Tests sit with the code they test**: unit tests inside each crate, integration tests in `crates/<name>/tests/`, JavaScript tests in each package's `test/` folder, and shared sample repositories in `tests/fixtures/`. See [docs/testing.md](docs/testing.md).
- **Small crates with one job each**, named `axle-<job>`, each with a short README.
- **Every package manager.** Anything that touches a package manager works with pnpm, npm, Yarn, Bun, nub and aube and is tested with all six. Docs and READMEs show the command for each, pnpm first.
- **Errors explain themselves:** what is wrong, and a hint that says how to fix it. Each error and warning has a code, the name of its page under `website/src/content/docs/docs/messages/`, and a test fails if a code has no page or a page has no code. The four messages printed inside a run's output, `not-ready-in-time`, `script-could-not-run`, `task-failed` and `undeclared-input`, have pages but no code, and the test knows them by name.
- **Stay within the [speed budgets](docs/testing.md#speed-budgets).** CI tests them.
- **Every new behaviour gets a test**, and every bug fix gets a test that would have caught it.
- **Keep dependencies few and current**, at their latest stable versions. Declare each version once: Rust crates in `[workspace.dependencies]` of the root `Cargo.toml`, and npm packages used by more than one package in the `catalog` of `pnpm-workspace.yaml`.
- **Commit messages are one line** in the [Conventional Commits](https://www.conventionalcommits.org) style, such as `feat: cache python tasks` or `fix: hash lockfile changes`.

## Code

The lint settings in `Cargo.toml` and `.oxlintrc.json` enforce most of this, and a warning fails `pnpm check`. If a lint gets in the way, change the code rather than silencing the lint.

**Rust**

- Return errors as typed values that say what went wrong, and let `Failed` carry them to the user with a hint. Don't `unwrap()`, and only `expect()` where the reason it can't fail is plain from the code around it.
- Keep each crate's public API small: items are private or `pub(crate)` unless another crate uses them.
- Work with `Path` and `PathBuf`, not strings, until a path is printed or hashed, and compare paths the same way on every system.
- Clone an `Arc` with `Arc::clone(&value)`, so it reads as cheap.
- Write a function for each step, named for what it does, rather than one long function with sections.

**TypeScript and JavaScript**

- Write ES modules for Node.js 26, using built-in modules such as `node:fs/promises`, `node:timers/promises` and `node:events` before adding a dependency.
- Parse untrusted input as `unknown` and narrow it with type guards, so a wrong shape fails with a clear message instead of later.
- Never leave a promise unhandled: await it, return it, or handle its error.
- Plugins follow the same layout: `src/plugin.ts`, tests in `test/`, and a README with the same sections as the others.
- Generators are TypeScript in `generators/<name>/generator.ts`, typed with `GeneratorInput` and `GeneratedFiles` from `@axle-rs/plugin`, which `pnpm typecheck` checks. Type `variables` with the variables in its `generator.toml`, choices as unions of their values.

**Both**

- Solve the same problem the same way everywhere. Before writing a helper, look for the one that already exists.
- Delete code, settings and docs that nothing uses anymore, instead of leaving them for later.

## Writing

The website, the READMEs, `docs/`, error messages and `--help` all speak with one voice.

- Lead with what the reader wants to do, then how, then the details.
- Use plain, specific words and short sentences. Use contractions, as in "doesn't" and "can't".
- Call each thing by one name everywhere, the same name the CLI uses.
- Show commands that work when copied, and output exactly as Axle prints it.
- Error messages are lowercase with no period at the end, and every error has a hint that says how to fix it.

## Licensing

Axle is dual licensed under [MIT](LICENSE-MIT) and [Apache-2.0](LICENSE-APACHE). Unless you say otherwise, any contribution you submit is licensed the same way, with no additional terms.
