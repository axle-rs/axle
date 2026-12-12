---
title: Rspack
description: Build every package with an Rspack config, with the bundle cached.
---

The Rspack plugin gives every package with an Rspack config a `build` task, and a `dev` task when the config has a dev server.

## Add it

```sh
axle add rspack
```

This writes it into the root `axle.toml`:

```toml
[plugins.rspack]
source = "npm:@axle-rs/plugin-rspack@1.0.0"
hash = "sha256-…"
```

## Tasks

A package or project with an `rspack.config` file, `.ts`, `.mts`, `.cts`, `.js`, `.mjs` or `.cjs`, in its folder gets:

| Task    | Command        | Settings                                                                                     |
| ------- | -------------- | -------------------------------------------------------------------------------------------- |
| `build` | `rspack build` | `outputs` the output folder                                                                  |
| `dev`   | `rspack serve` | when the config has a `devServer`; `persistent`, ready when Rspack prints that it `compiled` |

Each command runs through the repository's package manager, such as `pnpm exec rspack build`, so it uses the version the package installs.

The output folder is `output.path` in the config, read without running it, and `dist` by default. A plain string and `path.resolve(__dirname, 'out')` or `resolve(import.meta.dirname, 'out')`, with `join` too, are read; anything else, such as a variable, leaves `outputs` out, and Axle [finds the outputs](/docs/reference/cache/#outputs) the build writes itself.

## Scripts the repository already has

A package's own script wins. When its `package.json` has a script with a task's name that runs something else, such as `"build": "rspack build --mode production"`, the plugin leaves that task alone and Axle runs the script. A script that only runs Rspack the way the plugin would, `rspack build`, `rspack`, `rspack serve` or `rspack dev`, is replaced by the plugin's task, which runs the same command and adds its settings. The repository's `axle.toml` changes a task as it would any other, and wins over the plugin.

## Settings

| Setting | Default   | Meaning                                                |
| ------- | --------- | ------------------------------------------------------ |
| `build` | `"build"` | the name of the build task, or `false` to leave it out |
| `dev`   | `"dev"`   | the name of the dev server task, or `false`            |

```toml
[plugins.rspack]
source = "npm:@axle-rs/plugin-rspack@1.0.0"
hash = "sha256-…"
dev = false
```

The plugin's answers are kept until an `rspack.config.*`, a `package.json`, `pnpm-workspace.yaml` or a lockfile changes.
