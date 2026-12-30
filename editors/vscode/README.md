# Axle for VS Code

[Axle](https://axlers.dev), the build tool for monorepos, in VS Code and compatible editors. Fast, cached builds. One binary, zero config.

![The Axle sidebar with the tasks of web and how long each last took](https://raw.githubusercontent.com/axle-rs/axle/main/editors/vscode/images/sidebar.png)

- **The Axle sidebar** lists every package and its tasks, with whether each would come from the cache and when it last ran, such as `cached · 3.1s, 2 h ago`, updated as you save through `axle daemon`. Run a task, run it without its dependencies, or ask why it missed the cache.
- **A Run with Axle link** above each script in `package.json` runs it with Axle.
- **Runs are VS Code tasks** of `axle run --summarize`, in a terminal named after the task, so Axle looks exactly as it does when you type the command. The status bar shows how the last run went.
- **Axle: Show Task Graph** draws the tasks of a run, each after what it waits for.
- **Axle: Generate…** opens one form with every generator, the repository's, each plugin's and the built-in ones: fill in the options, see the files it would write as you go, then copy the matching `axle generate` command or generate. The generators of plugins you haven't added are listed too, with a button that adds the plugin.
- **Axle: Show Settings** shows the settings of the package you're in.
- **`axle.toml`** gets errors as you type, completion, hover and go-to-definition from `axle lsp`.
- **Set Up Axle** runs `axle init` in a repository without Axle.

![The task graph of build](https://raw.githubusercontent.com/axle-rs/axle/main/editors/vscode/images/graph.png)

![The Generate form for a component, with a preview of the files it writes](https://raw.githubusercontent.com/axle-rs/axle/main/editors/vscode/images/generate.png)

The extension uses the `axle.path` setting, otherwise `AXLE_BINARY`, then the Axle the repository installs, then `axle` on the `PATH`. See [editor integration](https://axlers.dev/docs/getting-started/editor-integration/) for the details.

## Developing

```sh
pnpm --filter axle build
pnpm --filter axle test
```

`pnpm build` bundles the extension into `dist/extension.cjs`. `pnpm test` runs the unit tests with Vitest, and reads real `axle` output when `target/debug/axle` is built or `AXLE_BINARY` names a binary.
