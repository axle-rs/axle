---
title: Astro
description: Build, serve, preview and check every Astro site, with the build output cached.
---

The Astro plugin gives every package with an Astro config a `build`, `dev`, `preview` and `typecheck` task, so a repository of Astro sites builds, caches, serves and checks them without a script for each.

## Add it

```sh
axle add astro
```

This writes it into the root `axle.toml`:

```toml
[plugins.astro]
source = "npm:@axle-rs/plugin-astro@1.0.0"
hash = "sha256-…"
```

## Tasks

A package or project with an `astro.config` file, `.mjs`, `.ts` or another config extension, in its folder gets:

| Task        | Command         | Settings                                                  |
| ----------- | --------------- | --------------------------------------------------------- |
| `build`     | `astro build`   | `outputs` the `outDir`, `dist` by default                 |
| `dev`       | `astro dev`     | `persistent`, ready when Astro prints its `Local` address |
| `preview`   | `astro preview` | `persistent`, after the `build`                           |
| `typecheck` | `astro check`   | `outputs` nothing, after the `build`                      |

`typecheck` waits for the site's `build`, because `astro build` and `astro check` write the same files in `node_modules/.astro` and can fail when they run at the same moment.

Each command runs through the repository's package manager, such as `pnpm exec astro build`, so it uses the version the package installs.

The output folder is read from the config without running it. When `outDir` is set to something other than a plain string, or to a folder outside the repository, the plugin leaves `outputs` out and Axle [finds the outputs](/docs/reference/cache/#outputs) the build writes itself.

## Scripts the repository already has

A package's own script wins. When its `package.json` has a script with a task's name that runs something else, such as `"dev": "astro dev --host"`, the plugin leaves that task alone and Axle runs the script. A script that runs the same command is replaced by the plugin's task, which runs it and adds its settings. The repository's `axle.toml` changes a task as it would any other, and wins over the plugin.

## Generators

`astro:page` writes a page, in the [Generate form](/docs/getting-started/editor-integration/) or with [`axle generate`](/docs/reference/generate/):

```sh
axle generate astro:page --set site=web --set "route=blog/[slug]"
```

That writes `src/pages/blog/[slug].astro` in the `web` site, wrapped in the `Layout` component from `src/layouts`. A dynamic route gets a `getStaticPaths` to fill in. `wrapped` is `false` for a page with no layout, and `layout` names another layout; it's asked only when the page is wrapped.

`astro:app` makes a site in `apps`, with a layout, a first page and the integrations you pick:

```sh
axle generate astro:app docs --set integrations=mdx,sitemap --set styling=tailwind
```

| Variable       | What it is                                           |
| -------------- | ---------------------------------------------------- |
| `name`         | the site's name in `package.json`                    |
| `integrations` | any of `react`, `vue`, `svelte`, `mdx` and `sitemap` |
| `styling`      | `none`, the default, or `tailwind` for Tailwind CSS  |

`astro:component` writes a component with typed `Props` and scoped styles, in `src/components` or the `directory` you give:

```sh
axle generate astro:component Hero --set site=docs
```

## Settings

| Setting     | Default       | Meaning                                                |
| ----------- | ------------- | ------------------------------------------------------ |
| `build`     | `"build"`     | the name of the build task, or `false` to leave it out |
| `dev`       | `"dev"`       | the name of the dev server task, or `false`            |
| `preview`   | `"preview"`   | the name of the preview task, or `false`               |
| `typecheck` | `"typecheck"` | the name of the type-checking task, or `false`         |

The plugin's answers are kept until an `astro.config.*`, a `package.json`, `pnpm-workspace.yaml` or a lockfile changes.
