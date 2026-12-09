---
title: Svelte
description: Build, serve, preview and check every SvelteKit app, and generate Svelte apps, libraries, components and routes.
---

The Svelte plugin gives every SvelteKit app a `build`, `dev`, `preview` and `typecheck` task, so a repository of SvelteKit apps builds, caches, serves and checks them without a script for each. Its generators make Svelte apps, libraries, components and SvelteKit routes.

## Add it

```sh
axle add svelte
```

This writes it into the root `axle.toml`:

```toml
[plugins.svelte]
source = "npm:@axle-rs/plugin-svelte@1.0.0"
hash = "sha256-…"
```

## Tasks

A package or project with `@sveltejs/kit` among its dependencies and a `vite.config` file, where SvelteKit 3 keeps its settings, or a `svelte.config` file, where earlier versions keep them, gets:

| Task        | Command                                                      | Settings                                                 |
| ----------- | ------------------------------------------------------------ | -------------------------------------------------------- |
| `build`     | `vite build`                                                 | `outputs` `.svelte-kit/output` and `build`               |
| `dev`       | `vite dev`                                                   | `persistent`, ready when Vite prints its `Local` address |
| `preview`   | `vite preview`                                               | `persistent`, after the `build`                          |
| `typecheck` | `svelte-kit sync && svelte-check --tsconfig ./tsconfig.json` | `outputs` nothing                                        |

Each command runs through the repository's package manager, such as `pnpm exec vite build`, so it uses the version the package installs.

`build` is where `adapter-node` and `adapter-static` write. Another adapter that writes elsewhere needs `outputs` set for `build` in the package's `axle.toml`. The [Vite plugin](/docs/official-plugins/vite/) leaves SvelteKit apps to this one, so the two can be added together.

## Scripts the repository already has

A package's own script wins. When its `package.json` has a script with a task's name that runs something else, such as `"dev": "vite dev --host"`, the plugin leaves that task alone and Axle runs the script. A script that runs the same command is replaced by the plugin's task, which runs it and adds its settings. The repository's `axle.toml` changes a task as it would any other, and wins over the plugin.

## Generators

Each runs in the [Generate form](/docs/getting-started/editor-integration/) or with [`axle generate`](/docs/reference/generate/).

`svelte:app` makes an app in `apps`, and links it to the repository's config packages, if it has them:

```sh
axle generate svelte:app web --set framework=sveltekit --set styling=tailwind
```

| Variable    | What it is                                                                            |
| ----------- | ------------------------------------------------------------------------------------- |
| `name`      | the app's name in `package.json`                                                      |
| `framework` | `sveltekit`, the default, or `vite` for a Svelte app on Vite alone                    |
| `styling`   | `none`, the default, or `tailwind` for Tailwind CSS                                   |
| `test`      | `true`, the default, for a component test with Vitest and Testing Library, or `false` |

`svelte:library` makes a component library in `packages`, packaged with `svelte-package`, which the repository's apps import:

```sh
axle generate svelte:library @acme/ui
```

`svelte:component` writes a component that takes its props with `$props()`, with its test unless `test` is `false`:

```sh
axle generate svelte:component DatePicker --set package=@acme/ui
```

It goes in `src/lib/components`, or the `directory` you give.

`svelte:route` writes a SvelteKit page:

```sh
axle generate svelte:route --set app=web --set "route=blog/[slug]" --set load=server
```

| Variable    | What it is                                                                            |
| ----------- | ------------------------------------------------------------------------------------- |
| `app`       | the SvelteKit app the page goes in                                                    |
| `route`     | its folder under `src/routes`, such as `blog/[slug]` or `(marketing)/about`           |
| `load`      | `none`, the default, `universal` for a `+page.ts` or `server` for a `+page.server.ts` |
| `files`     | any of `layout` and `error`, written beside `+page.svelte`                            |
| `directory` | the routes' folder, `src/routes` unless you give another                              |

The page reads its data with `$props()`, typed with `PageProps`, which SvelteKit 2.16 and later generate.

## Settings

| Setting     | Default       | Meaning                                                |
| ----------- | ------------- | ------------------------------------------------------ |
| `build`     | `"build"`     | the name of the build task, or `false` to leave it out |
| `dev`       | `"dev"`       | the name of the dev server task, or `false`            |
| `preview`   | `"preview"`   | the name of the preview task, or `false`               |
| `typecheck` | `"typecheck"` | the name of the type-checking task, or `false`         |

The plugin's answers are kept until a `svelte.config.*`, a `vite.config.*`, a `package.json`, `pnpm-workspace.yaml` or a lockfile changes.
