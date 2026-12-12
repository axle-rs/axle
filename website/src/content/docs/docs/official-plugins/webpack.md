---
title: webpack
description: Build every package with a webpack config, with the bundle cached.
---

The webpack plugin gives every package with a webpack config a `build` task, and a `dev` task when the config has a dev server.

## Add it

```sh
axle add webpack
```

This writes it into the root `axle.toml`:

```toml
[plugins.webpack]
source = "npm:@axle-rs/plugin-webpack@1.0.0"
hash = "sha256-…"
```

## Tasks

A package or project with a `webpack.config` file, `.ts`, `.mts`, `.cts`, `.js`, `.mjs` or `.cjs`, in its folder gets:

| Task    | Command         | Settings                                                                                      |
| ------- | --------------- | --------------------------------------------------------------------------------------------- |
| `build` | `webpack build` | `outputs` the output folder                                                                   |
| `dev`   | `webpack serve` | when the config has a `devServer`; `persistent`, ready when webpack prints that it `compiled` |

Each command runs through the repository's package manager, such as `pnpm exec webpack build`, so it uses the version the package installs.

The output folder is `output.path` in the config, read without running it, and `dist` by default. A plain string and `path.resolve(__dirname, 'out')` or `resolve(import.meta.dirname, 'out')`, with `join` too, are read; anything else, such as a variable, leaves `outputs` out, and Axle [finds the outputs](/docs/reference/cache/#outputs) the build writes itself.

## Scripts the repository already has

A package's own script wins. When its `package.json` has a script with a task's name that runs something else, such as `"build": "webpack --mode production"`, the plugin leaves that task alone and Axle runs the script. A script that only runs webpack the way the plugin would, `webpack build`, `webpack`, `webpack serve` or `webpack dev`, is replaced by the plugin's task, which runs the same command and adds its settings. The repository's `axle.toml` changes a task as it would any other, and wins over the plugin.

## Settings

| Setting | Default   | Meaning                                                |
| ------- | --------- | ------------------------------------------------------ |
| `build` | `"build"` | the name of the build task, or `false` to leave it out |
| `dev`   | `"dev"`   | the name of the dev server task, or `false`            |

```toml
[plugins.webpack]
source = "npm:@axle-rs/plugin-webpack@1.0.0"
hash = "sha256-…"
build = "bundle"
```

The plugin's answers are kept until a `webpack.config.*`, a `package.json`, `pnpm-workspace.yaml` or a lockfile changes.
