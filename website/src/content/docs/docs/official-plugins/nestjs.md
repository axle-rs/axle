---
title: NestJS
description: Build, serve and start every NestJS app, with the build output cached.
---

The NestJS plugin gives every NestJS app a `build`, `dev` and `start` task, so a repository of Nest services builds, caches and runs them without a script for each.

## Add it

```sh
axle add nestjs
```

This writes it into the root `axle.toml`:

```toml
[plugins.nestjs]
source = "npm:@axle-rs/plugin-nestjs@1.0.0"
hash = "sha256-…"
```

## Tasks

A package or project with a `nest-cli.json` in its folder gets:

| Task    | Command              | Settings                                                          |
| ------- | -------------------- | ----------------------------------------------------------------- |
| `build` | `nest build`         | `outputs` `dist`                                                  |
| `dev`   | `nest start --watch` | `persistent`, ready when Nest prints that the application started |
| `start` | `nest start`         | `persistent`, ready the same way                                  |

Each command runs through the repository's package manager, such as `pnpm exec nest build`, so it uses the version the package installs.

A `nest-cli.json` that sets another output folder needs `outputs` set for `build` in the package's `axle.toml`.

## Scripts the repository already has

A package's own script wins. When its `package.json` has a script with a task's name that runs something else, such as `"start": "node dist/main"`, the plugin leaves that task alone and Axle runs the script. A script that runs the same command is replaced by the plugin's task, which runs it and adds its settings. The repository's `axle.toml` changes a task as it would any other, and wins over the plugin.

## Generators

Each runs in the [Generate form](/docs/getting-started/editor-integration/) or with [`axle generate`](/docs/reference/generate/).

`nestjs:app` makes an app in `apps`, with a module, a controller and a service, and a Jest test unless `test` is `false`:

```sh
axle generate nestjs:app api
```

It listens on `PORT`, or else on the first port from 3000 that no other Nest app in the repository listens on, so `axle run dev` can start them all.

`nestjs:resource` writes a resource in its own folder: its module, a controller with the create, read, update and delete routes, a service that keeps the items in memory, and the service's test:

```sh
axle generate nestjs:resource blog-posts --set app=api
```

Its name is in kebab-case and plural, and makes the `BlogPostsModule`, `BlogPostsController` and `BlogPostsService` classes. It adds the module to the `imports` of the app's `app.module.ts`, so its routes are served right away.

## Settings

| Setting | Default   | Meaning                                                |
| ------- | --------- | ------------------------------------------------------ |
| `build` | `"build"` | the name of the build task, or `false` to leave it out |
| `dev`   | `"dev"`   | the name of the watching server task, or `false`       |
| `start` | `"start"` | the name of the server task, or `false`                |

The plugin's answers are kept until a `nest-cli.json`, a `package.json`, `pnpm-workspace.yaml` or a lockfile changes.
