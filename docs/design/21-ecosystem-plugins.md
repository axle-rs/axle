# Design: plugins for Rust, Go, .NET, Gradle and Maven

The [plugin protocol](08-plugins.md) lets a program in any language tell Axle about projects it can't see. The Python plugin showed the shape: written in its ecosystem's language, run with the tool every repository it serves already has, standard library only. Five more official plugins follow it, so a repository of JavaScript packages, Rust crates, Go modules, .NET projects and JVM builds runs in one graph, with one cache and one `--affected`.

## What the user sees

```toml
[plugins.cargo]
source = "npm:@axle-rs/plugin-cargo@1.0.0"
hash = "sha256-…"
tasks = { lint = "clippy --all-targets -- -D warnings" }
```

- `axle add cargo`, `go`, `dotnet`, `gradle` or `maven` adds one. Each needs only the tool its repositories already use: `cargo`, `go` 1.22, the .NET 11 SDK, or a JDK 22 for Gradle and Maven.
- `axle list` shows the crates, modules and projects each finds with the kind `plugin`, with the dependencies between them, and `axle run build test` runs them in order and caches each.
- Every plugin takes the same setting: `tasks`, a table from task name to the tool's command and arguments, which the plugin places after the tool and its own way of choosing the project (`cargo <command> -p <crate>`, `go <command>`, `dotnet <command> <project file>`, `mvn -f <top> -pl :<module> -am <goals>`, `gradlew :<path>:<task>`), a table with that in `run` and any task settings, or `false` to leave a task out.

| Plugin   | Projects                                                              | Tasks                                                                                                             | Versions from           |
| -------- | --------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- | ----------------------- |
| `cargo`  | workspace members and standalone crates, from `cargo metadata`        | `build`, `test`, `lint` (`clippy`), `format` (`fmt`)                                                              | `Cargo.lock`            |
| `go`     | every `go.mod`, with `go.work` workspaces                             | `build`, `test`, `lint` (`go vet`), `format` (`go fmt`), `dev` (`go run .`)                                       | `go.sum`, `go.work.sum` |
| `dotnet` | the projects solutions list, or every `.csproj` and `.fsproj`         | `build`, `lint` and `format` (`dotnet format`), `test` for test projects, `dev` (`dotnet watch`) for web projects | `packages.lock.json`    |
| `gradle` | the projects of each `settings.gradle(.kts)`                          | `build` (`assemble`), `test`                                                                                      | `gradle.lockfile`       |
| `maven`  | the modules of each top `pom.xml`, through `<modules>` and `<parent>` | `build` (`package -DskipTests`), `test`                                                                           | none                    |

## Rules

- **A project's hash covers what its tool reads.** Each task's `inputs` are `default` and `^default`, its own files and those of every project it depends on, plus the files outside the project that the tool reads: the workspace's `Cargo.toml` and any `.cargo/config.toml` and `rust-toolchain.toml` above the crate, the `go.work`, the `Directory.Build.props` family, `global.json` and `NuGet.config` above a .NET project, the poms and `.mvn` folder above a Maven module, and the settings, root build file, properties, version catalogs, wrapper settings, `buildSrc` and `build-logic` of a Gradle build.
- **The variables that change a build change its hash**, such as `RUSTFLAGS`, `GOOS`, `Configuration` and `ORG_GRADLE_PROJECT_*`, and the ones a tool needs to find its home, caches and credentials are passed through without changing it. `DOTNET_*` is passed through so that `DOTNET_CLI_TELEMETRY_OPTOUT` reaches `dotnet` in strict mode.
- **Axle doesn't cache what the tool already keeps.** Cargo's `target`, Go's build cache and Gradle's `build` folder and build cache know what is out of date across projects, so their tasks store no outputs: a hit skips the tool, a miss runs it, and it does only what changed. .NET stores `bin` and `obj`, and Maven `target`, because those belong to one project and their tools rebuild them otherwise.
- **Two tasks never write the same files at once.** `dotnet build` and `mvn -am` build what a project references, so `build` keeps waiting for the `build` of every project it depends on, as every Axle task does by default, and `test` also waits for its own `build`. Cargo and Gradle lock their own folders.
- **Dependencies are only the ones that make a project build from the repository.** A Go module that `require`s another without a local `replace` or a shared `go.work` downloads it, so it isn't a dependency. Cargo's `[dev-dependencies]` aren't dependencies, since two crates may use each other in their tests and Axle would see a circle; the tasks that compile tests read those crates' files instead.
- **The plugins read files, never run the build**, except `cargo metadata --no-deps`, which needs no network and reads nothing Cargo would download. Gradle's build files are code, so the Gradle plugin reads `include`, `project(":x")` and `projects.x` as text, and its page lists what that misses.

## Code

- **`plugins/cargo`:** Rust, its own workspace and `Cargo.lock`, outside Axle's, run with `cargo run --quiet --frozen --release`. A small JSON reader and writer, the JSON-RPC loop, `cargo metadata`, and a `Cargo.lock` reader.
- **`plugins/go`:** Go, `go 1.22` in `go.mod`, run with `go run .`, reading `go.mod`, `go.work` and `go.sum` line by line.
- **`plugins/dotnet`:** C#, a file-based app run with `dotnet run --file main.cs`, with `System.Text.Json` and `System.Xml.Linq`; its tests are an MSTest project.
- **`plugins/gradle`, `plugins/maven`:** Java, run with `java src/axle/<name>/Main.java`.
- **`plugins/java-shared`:** the code both share: in Java, JSON, JSON-RPC, finding files and reading `tasks`, and `generators/java.ts`, the sources their generators write. `scripts/java-shared.ts` copies it into each plugin's `src` and `generators` before its tests run and before it's packed.
- **`scripts/if-installed.ts`:** runs a plugin's tests only when its toolchain is installed, unless `AXLE_TEST_TOOLCHAINS` is set, as CI does.

## Tests

- Each plugin's own tests in its language: `cargo test`, `go test`, `dotnet test`, and for Java a small runner compiled with `javac --release 22 -Xlint:all -Werror`. Each covers discovery, dependencies, versions, settings and the protocol from a real process.
- An end-to-end test for each in `crates/axle-cli/tests/<name>_plugin.rs`, running the real `axle` on a sample repository: listed with its dependencies, then built, then built again from the cache, then rebuilt after a change, for Cargo, Go and .NET. The Gradle and Maven tests check discovery everywhere and run the build only where `gradle` or `mvn` is installed. `axle_test_utils::installed` skips a test whose toolchain is missing, unless `AXLE_TEST_TOOLCHAINS` is set.
- CI's checks job installs Go, the .NET SDK, a JDK and Gradle, and sets `AXLE_TEST_TOOLCHAINS`.

## Out of scope

- Batch mode. See the decisions.
- Running Gradle to learn its projects and dependencies, which would be exact but take seconds for every change to a build file.
- Maven profiles, `<dependencyManagement>` and plugin dependencies between modules.

## Decisions

1. **Each plugin is written in its ecosystem's language and run by the tool its users already have,** as the Python plugin is, so contributors from that ecosystem can read it and users install nothing. The cost is five toolchains to test the repository; the tests skip a missing one locally, and CI requires all.
2. **Standard library only, in every language.** A dependency means a download on the first start, which may be offline or behind a proxy, and a compile long enough to hit the 30-second limit. So the Rust, C# and Java plugins carry a small JSON reader each, and the Rust plugin reads `Cargo.lock` without a TOML library.
3. **The Cargo plugin has its own workspace,** with an empty `[workspace]` in its `Cargo.toml`, so it builds the same inside Axle's repository, inside a user's, and in Axle's cache folder. Axle's `cargo` commands and `cargo deny` don't see it; `pnpm test` and `pnpm lint` run its `cargo test`, `cargo fmt` and `cargo clippy`. It builds in release, which takes about four seconds the first time and leaves about two megabytes in its `target`, which the plugin host hashes with the plugin's files; the build doesn't change on later starts.
4. **The .NET plugin is a file-based app,** `dotnet run --file main.cs` with an `#:include` for each source file. `dotnet run --project` took several seconds on every start, because MSBuild checks the project each time, while a file-based app takes about half a second once built and keeps its build outside the plugin's folder. `#:include` needs the .NET 11 SDK, and listing files rather than a glob keeps the fast path.
5. **Gradle and Maven plugins are in Java, not Kotlin.** Kotlin was the first plan for Gradle, but a Kotlin plugin needs a Kotlin compiler, while every Gradle and Maven build already has a JDK, and the JDK's source launcher runs a program made of several source files straight from source since JDK 22. Starting takes two to four seconds, since the launcher compiles in memory each time, which Axle's cache of answers makes rare.
6. **The Java code both share has one tracked copy,** in `plugins/java-shared`, copied into each plugin's `src` by a script before testing and packing. The source launcher only finds files under the folder of the file it starts and has no source path option, and npm's `files` can't include anything outside the package, so each published package needs its own copy, but the repository keeps one.
7. **Projects are named as their ecosystem names them:** the package name for Cargo, the full module path for Go, the project file's name for .NET, the `artifactId` for Maven and the last part of the project path for Gradle, which has no colons that would clash with Axle's filters.
8. **Commands run in the project's folder and choose the project the tool's way,** rather than changing folder first, so `cmd` and `sh` both run them. Maven and Gradle wrappers are reached by a relative path, which `cmd` only accepts with backslashes, so those commands are built for the system the plugin runs on.
9. **No batch mode.** Cargo builds several crates together with the features all of them ask for, so a crate could pass in a batch and fail on its own, and Axle would cache the wrong result. Go's build cache is already shared and safe for parallel commands, so a batch would save nothing. MSBuild, Maven and Gradle report one result and one log for the whole build, so a batch would have to guess from the log which project failed, and the Gradle daemon already keeps the JVM warm. Each could come back once a tool reports exact results per project.
10. **Versions come from each ecosystem's lockfile,** named in `lockfiles` so that Axle hashes versions rather than the file: `Cargo.lock` through every dependency of a crate, `go.sum` without its `/go.mod` lines, which are modules only read for their requirements, `packages.lock.json` and `gradle.lockfile`. Maven has no lockfile, and a module's versions are in the poms its tasks already read.
