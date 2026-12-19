---
title: Storybook
description: Build and serve the Storybook of every package that has one, with the static build cached.
---

The Storybook plugin gives every package with a `.storybook` folder a `build-storybook` and a `storybook` task.

## Add it

```sh
axle add storybook
```

This writes it into the root `axle.toml`:

```toml
[plugins.storybook]
source = "npm:@axle-rs/plugin-storybook@1.0.0"
hash = "sha256-…"
```

## Tasks

A package or project with a `.storybook/main` file, `.ts`, `.mts`, `.cts`, `.js`, `.mjs` or `.cjs`, gets:

| Task              | Command           | Settings                                                                    |
| ----------------- | ----------------- | --------------------------------------------------------------------------- |
| `build-storybook` | `storybook build` | `inputs` the package's files and `.storybook`, `outputs` `storybook-static` |
| `storybook`       | `storybook dev`   | `persistent`, ready when Storybook prints that it `started`                 |

Each command runs through the repository's package manager, such as `pnpm exec storybook build`, so it uses the version the package installs.

`.storybook` is added to the inputs because Git may not see it as part of the package's sources. A build that writes elsewhere, with `--output-dir`, should set `outputs` in the package's `axle.toml`.

## Scripts the repository already has

A package's own script wins. When its `package.json` has a script with a task's name that runs something else, such as `"storybook": "storybook dev -p 7007"`, the plugin leaves that task alone and Axle runs the script. A script that only runs the same command, or `storybook dev -p 6006` on Storybook's own port as `storybook init` and `storybook:setup` write it, is replaced by the plugin's task, which runs the same command and adds its settings. The repository's `axle.toml` changes a task as it would any other, and wins over the plugin.

## Generators

`storybook:story` writes the stories for a React component beside it, in the [Generate form](/docs/getting-started/editor-integration/) or with [`axle generate`](/docs/reference/generate/):

```sh
axle generate storybook:story DatePicker --set package=ui
```

That writes `src/components/DatePicker.stories.tsx` in the `ui` package, importing `DatePicker` from `./DatePicker`, and a starter `DatePicker.tsx` when there is no such component yet, so the stories build from the start. `framework` is the Storybook framework its types come from: `react-vite`, the default, `nextjs-vite`, `nextjs` or `react-webpack5`. `directory` is the component's folder, `src/components` unless you give another.

`storybook:setup` sets Storybook up in a package:

```sh
axle generate storybook:setup --set package=web --set framework=react-vite
```

It writes `.storybook/main.ts` and `.storybook/preview.ts`, and adds `storybook` and `build-storybook` scripts. `framework` is `react-vite`, the default, `vue3-vite` or `sveltekit`. For React it adds `react-docgen` too, which reads components' props for Controls and the docs when the package uses TypeScript 7, as `storybook init` does. It adds scripts and packages to the package's `package.json` and keeps what's there; it stops without writing anything if one of its files is already there.

## Settings

| Setting | Default             | Meaning                                                |
| ------- | ------------------- | ------------------------------------------------------ |
| `build` | `"build-storybook"` | the name of the build task, or `false` to leave it out |
| `dev`   | `"storybook"`       | the name of the dev server task, or `false`            |

```toml
[plugins.storybook]
source = "npm:@axle-rs/plugin-storybook@1.0.0"
hash = "sha256-…"
build = "build-stories"
```

The plugin's answers are kept until a `.storybook/main.*`, a `package.json`, `pnpm-workspace.yaml` or a lockfile changes.
