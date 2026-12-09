# Testing

Tests sit next to the code they test.

| Where                                                                      | Tests                                                                                                                                            | Runner                   |
| -------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------ |
| inside each crate's `src/`                                                 | Rust unit tests, in a `#[cfg(test)] mod tests` at the end of the file they test                                                                  | `cargo`                  |
| `crates/<name>/tests/`                                                     | Rust integration tests, through the crate's public API; for `axle-cli`, through the built binary                                                 | `cargo`                  |
| `editors/vscode/test/`                                                     | the VS Code extension, including that its manifest matches its code and reads real `axle` output                                                 | Vitest                   |
| `editors/vscode/test/vscode/`                                              | the extension running in VS Code on a copy of `tests/fixtures/tasks`                                                                             | `@vscode/test-electron`  |
| `editors/jetbrains/src/test/`                                              | the JetBrains plugin: plain functions, and the tool window, gutter icons and run configuration in the IDE with real `axle` output                | JUnit, IntelliJ Platform |
| `npm/axle/test/`                                                           | the npm launcher finding the right binary, and end-to-end runs of the real binary through it                                                     | Vitest                   |
| `npm/create-axle/test/`                                                    | `create-axle`                                                                                                                                    | Vitest                   |
| `npm/plugin/test/`                                                         | the plugin kit: every message of the protocol, in memory and from a real process                                                                 | Vitest                   |
| `plugins/python/tests/`                                                    | the Python plugin: uv workspaces, `uv.lock`, its settings and the protocol from a real process                                                   | pytest                   |
| `plugins/cargo/src/`, `plugins/cargo/tests/`                               | the Cargo plugin: `cargo metadata`, `Cargo.lock`, its settings and the protocol from a real process                                              | `cargo test`             |
| `plugins/go/*_test.go`                                                     | the Go plugin: `go.mod`, `go.work`, `go.sum`, its settings and the protocol from a real process                                                  | `go test`                |
| `plugins/dotnet/tests/`                                                    | the .NET plugin: solutions, projects, `packages.lock.json`, its settings and the protocol from a real process                                    | MSTest                   |
| `plugins/gradle/test/`, `plugins/maven/test/`, `plugins/java-shared/test/` | the Gradle and Maven plugins and the Java code they share, with a small runner that needs only the JDK                                           | `javac` and `java`       |
| `plugins/<name>/test/`                                                     | the TypeScript plugins, the JavaScript tool plugins and Docker: their answers for sample repositories, and the real binary using them            | Vitest                   |
| `plugins/owners/test/`                                                     | the owners plugin: the `CODEOWNERS` it writes with the kit's testing helper, then `axle sync` with the real binary on a repository               | Vitest                   |
| `plugins/conformance/test/`                                                | the conformance plugin: each rule with the kit's testing helper, then `axle boundaries` with the real binary on a repository                     | Vitest                   |
| `npm/create-axle-plugin/test/`                                             | `create-axle-plugin`, and that a plugin it creates passes its own type check and tests, builds and answers Axle                                  | Vitest                   |
| `scripts/test/`                                                            | the helper scripts: clean, bootstrap, icons, licenses and vscode                                                                                 | Vitest                   |
| `benchmarks/test/`                                                         | the benchmark: the generated repositories, the build script, reading each tool's summary and the statistics                                      | Vitest                   |
| `tests/fixtures/`                                                          | not tests: sample monorepos shared by the Rust tests, each with its `expected.json`, and example plugins under `plugins/`, one made with the kit |                          |

`axle-test-utils` holds helpers the Rust tests share, such as `repo()`, which writes a temporary monorepo from a list of files, and `axle!`, which runs the `axle` binary in a folder with a clean environment.

## Running them

```sh
pnpm test
```

runs everything: first `cargo test`, which also builds the `axle` binary, then each package's Vitest tests, including the end-to-end tests that need that binary.

To run one part:

| Command                                                                                              | Runs                                      |
| ---------------------------------------------------------------------------------------------------- | ----------------------------------------- |
| `cargo test -p axle-repository`                                                                      | one crate's unit and integration tests    |
| `cargo test -p axle-cli --test list`                                                                 | one integration test file                 |
| `pnpm --filter axle test`                                                                            | the VS Code extension's tests             |
| `pnpm --filter axle test:vscode`                                                                     | the extension in VS Code                  |
| `./gradlew test` in `editors/jetbrains`                                                              | the JetBrains plugin's tests              |
| `pnpm --filter @axle-rs/axle test`                                                                   | the launcher's tests and end-to-end tests |
| `pnpm --filter create-axle test`                                                                     | `create-axle`'s tests                     |
| `pnpm --filter @axle-rs/plugin test`                                                                 | the plugin kit's tests                    |
| `uv run pytest` in `plugins/python`                                                                  | the Python plugin's tests                 |
| `pnpm --filter @axle-rs/plugin-cargo test`                                                           | the Cargo plugin's tests                  |
| `pnpm --filter @axle-rs/plugin-go test`                                                              | the Go plugin's tests                     |
| `pnpm --filter @axle-rs/plugin-dotnet test`                                                          | the .NET plugin's tests                   |
| `pnpm --filter @axle-rs/plugin-gradle --filter @axle-rs/plugin-maven --filter axle-java-shared test` | the Gradle and Maven plugins' tests       |
| `pnpm --filter @axle-rs/plugin-vite test`                                                            | one TypeScript plugin's tests             |
| `pnpm --filter @axle-rs/plugin-owners test`                                                          | the owners plugin's tests                 |
| `pnpm --filter axle-scripts test`                                                                    | the helper scripts' tests                 |
| `pnpm --filter axle-comparison test`                                                                 | the benchmark's tests                     |

The tests of the Go, .NET, Gradle and Maven plugins, and the end-to-end tests in `axle-cli/tests/<name>_plugin.rs`, need Go 1.22, the .NET 11 SDK or JDK 22 and newer, and skip with a message when theirs isn't installed. The Gradle and Maven end-to-end tests also run a real build where `gradle` or `mvn` is installed. CI installs them all and sets `AXLE_TEST_TOOLCHAINS`, so a missing one fails.

The tests that run scripts need Node.js and npm. The ones in `axle-cli/tests/package_managers.rs` also use pnpm, Yarn, Bun, nub and aube, and skip the ones that aren't installed; CI installs all of them, with Yarn 1 and Yarn 4, and sets `AXLE_TEST_PACKAGE_MANAGERS` so that a missing one fails.

`test:vscode` starts VS Code with the extension on a copy of a fixture, checks the sidebar, CodeLens and task provider, runs a task and checks the status bar and the cache icon, then edits `axle.toml` and checks the language server's errors and completion. It needs `target/debug/axle` or `AXLE_BINARY`, and downloads VS Code into `.vscode-test` the first time; set `VSCODE_EXECUTABLE` to a VS Code you have installed to skip that. `pnpm test` leaves it out because it opens a window; CI runs it in its own job, **VS Code extension**, under `xvfb-run`.

The JetBrains plugin's tests run under Gradle with JDK 25, outside `pnpm test`. The IntelliJ Platform tests copy `tests/fixtures/tasks` into a test project, read it with `target/debug/axle` or `AXLE_BINARY`, check the tool window's tree and the gutter icons in a `package.json`, and save and run an Axle run configuration. CI runs them in their own job, **JetBrains plugin**.

The end-to-end tests fail with a clear message if the binary hasn't been built yet; run `pnpm build` first when running them on their own.

Each TypeScript plugin's end-to-end test, in `test/axle.test.ts`, bundles the plugin, writes a sample npm workspace with a stand-in for the tool it runs, installs it with `npm install --offline` and runs `target/debug/axle` there, so it needs no network and no real Vite, Jest or Docker. [plugins/testing.mts](../plugins/testing.mts) holds what they share. A plugin's tsconfig maps `@axle-rs/plugin` to the kit's source, so its type check, tests and bundle don't wait for the kit to be built.

## Speed budgets

Axle promises to stay within these times, and each has a test that fails when it doesn't.

| What                                                                 | Budget                            |
| -------------------------------------------------------------------- | --------------------------------- |
| `axle --version`, including the time the system takes to start it    | 20 ms                             |
| Discovering 1,000 packages                                           | 100 ms                            |
| Planning `axle run build` across 1,000 packages, with nothing to run | 150 ms                            |
| Axle's own overhead for each task it starts                          | 5 ms                              |
| Working out what 1,000 changed files affect across 1,000 packages    | 150 ms                            |
| Hashing 10,000 unchanged files                                       | 200 ms                            |
| A full cache hit of `axle run build` across 1,000 packages           | 300 ms                            |
| Reading and merging `axle.toml` for 1,000 projects                   | 50 ms                             |
| Showing 500,000 lines of output from two tasks in the terminal UI    | 1.5 times a plain terminal's time |
| Laying out the project graph of 1,000 packages                       | 50 ms                             |

The tests only check the time in a release build:

```sh
cargo test -p axle-benchmarks -p axle-cli --release --test speed -- --test-threads=1
```

They live in `axle-benchmarks`, except the ones that time the `axle` binary itself, start-up, the full cache hit and the terminal UI, which are in `axle-cli`. The graph layout budget is checked by `axle-query`'s `layout` tests:

```sh
cargo test -p axle-query --release --test layout
```

CI runs both in their own job, **Speed budgets**, so a change that breaks a budget fails CI.

## Writing tests

- Put a unit test in the file it tests, and an integration test in the crate's `tests/` folder.
- Add a sample repository to `tests/fixtures/` when several tests need it, with an `expected.json`; for one test, build it with `axle_test_utils::repo` instead.
- Test behaviour through public interfaces, the way the code is used, not its internals.
- Give each test a name that reads as a sentence describing the behaviour, such as `passes_the_exit_code_of_a_failing_command_through`.
- Every bug fix comes with a test that fails without the fix.
- `axle.schema.json` in `npm/axle` is generated from `axle-config`, and a test fails when it's out of date. Run `cargo test -p axle-config` with `AXLE_WRITE_SCHEMA=1` set to write it again after changing a key.
- `events.schema.json` in `npm/axle`, the JSON Schema of the run events, is generated from `axle-run` the same way. Run `cargo test -p axle-run --test schema` with `AXLE_WRITE_SCHEMA=1` set to write it again after changing an event.
