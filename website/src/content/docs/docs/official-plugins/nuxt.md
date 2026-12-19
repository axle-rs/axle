---
title: Nuxt
description: Build, serve and preview every Nuxt app, with the build output cached.
---

The Nuxt plugin gives every package with a Nuxt config a `build`, `dev` and `preview` task, so a repository of Nuxt apps builds, caches and serves them without a script for each.

## Add it

```sh
axle add nuxt
```

This writes it into the root `axle.toml`:

```toml
[plugins.nuxt]
source = "npm:@axle-rs/plugin-nuxt@1.0.0"
hash = "sha256-…"
```

## Tasks

A package or project with a `nuxt.config` file, `.ts`, `.mts`, `.cts`, `.js`, `.mjs` or `.cjs`, in its folder gets:

| Task      | Command        | Settings                                        |
| --------- | -------------- | ----------------------------------------------- |
| `build`   | `nuxt build`   | `outputs` `.output` and `.nuxt`                 |
| `dev`     | `nuxt dev`     | `persistent`, ready when Nuxt prints `Ready in` |
| `preview` | `nuxt preview` | `persistent`, after the `build`                 |

Each command runs through the repository's package manager, such as `pnpm exec nuxt build`, so it uses the version the package installs.

`.output` is the server and the public files Nuxt builds, and `.nuxt` the code it generates. A config that moves them, with `buildDir` or Nitro's `output`, should set `outputs` for `build` in the package's `axle.toml`.

## Scripts the repository already has

A package's own script wins. When its `package.json` has a script with a task's name that runs something else, such as `"dev": "nuxi dev --tunnel"`, the plugin leaves that task alone and Axle runs the script. A script that only runs Nuxt the way the plugin would, through `nuxt` or `nuxi`, is replaced by the plugin's task, which runs the same command and adds its settings. The repository's `axle.toml` changes a task as it would any other, and wins over the plugin.

## Generators

`nuxt:page` writes a page, in the [Generate form](/docs/getting-started/editor-integration/) or with [`axle generate`](/docs/reference/generate/):

```sh
axle generate nuxt:page --set app=web --set "route=blog/[slug]" --set fetch=true --set url=/api/posts
```

That writes `app/pages/blog/[slug].vue` in the `web` app. With `fetch`, the page reads `url` with `useFetch`; `url` is asked only then. `directory` is `app/pages`, where Nuxt 4 looks, or `pages` for an app that keeps the older layout. When the app's `app.vue` still shows `<NuxtWelcome />`, as a new Nuxt app does, the generator replaces it with `<NuxtPage />`, so the page is shown.

`nuxt:server-route` writes a server route in `server/api`, or in `server/routes` for a route that starts with `routes/`, outside the `/api` prefix, which answers one method, or any when `method` is `any`, the default:

```sh
axle generate nuxt:server-route --set app=web --set "route=users/[id]" --set method=get
```

That writes `server/api/users/[id].get.ts`, which reads `id` with `getRouterParam`. A `post`, `put` or `patch` route reads its body with `readBody`.

## Settings

| Setting   | Default     | Meaning                                                |
| --------- | ----------- | ------------------------------------------------------ |
| `build`   | `"build"`   | the name of the build task, or `false` to leave it out |
| `dev`     | `"dev"`     | the name of the dev server task, or `false`            |
| `preview` | `"preview"` | the name of the preview task, or `false`               |

```toml
[plugins.nuxt]
source = "npm:@axle-rs/plugin-nuxt@1.0.0"
hash = "sha256-…"
preview = false
```

The plugin's answers are kept until a `nuxt.config.*`, a `package.json`, `pnpm-workspace.yaml` or a lockfile changes.
