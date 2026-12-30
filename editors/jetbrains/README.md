# Axle for JetBrains IDEs

[Axle](https://axlers.dev), the build tool for monorepos, in IntelliJ IDEA, WebStorm and the other JetBrains IDEs, from version 2026.3. Fast, cached builds. One binary, zero config.

![The Axle tool window with the tasks of web and how long each last took](images/tasks.png)

- **The Axle tool window** lists every package and its tasks, with whether each would come from the cache and when it last ran, such as `cached · 3.1s, 2 h ago`, updated as you save through `axle daemon`. Run a task, run it without its dependencies, or ask why it missed the cache.
- **A gutter icon** beside each script in `package.json` runs it with Axle.
- **Runs** appear in the Run tool window, through an Axle run configuration of `axle run --summarize` that you can save and share.
- **Show Task Graph** draws the tasks of a run, each after what it waits for, in a tab of the tool window.
- **Generate…** opens one form, in an editor tab, with every generator, the repository's, each plugin's and the built-in ones: fill in the options, see the files it would write as you go, then copy the matching `axle generate` command or generate. The generators of plugins you haven't added are listed too, with a button that adds the plugin.
- **Show Settings** shows the settings of the package you're in.
- **`axle.toml`** gets errors as you type, completion, hover and go-to-definition from `axle lsp`.
- **Set Up Axle** runs `axle init` in a repository without Axle.

![The task graph of build](images/graph.png)

![The Generate form for a component, with a preview of the files it writes](images/generate.png)

The plugin uses the binary set under **Settings | Tools | Axle**, otherwise `AXLE_BINARY`, then the Axle the repository installs, then `axle` on the `PATH`. See [editor integration](https://axlers.dev/docs/getting-started/editor-integration/) for the details.

## Developing

You need JDK 25. Gradle and the IntelliJ Platform download themselves the first time.

```sh
cargo build --bin axle
cd editors/jetbrains
./gradlew build
./gradlew runIde
```

`build` compiles the plugin into `build/distributions` and runs its tests: JUnit tests for the plain functions, and IntelliJ Platform tests of the tool window, the gutter icons and the run configuration on a copy of `tests/fixtures/tasks` with the real `axle`, from `target/debug` or `AXLE_BINARY`. `runIde` opens an IDE with the plugin loaded. On Windows, use `gradlew.bat`.
