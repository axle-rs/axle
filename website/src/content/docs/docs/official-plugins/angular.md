---
title: Angular
description: Build, serve and test every Angular workspace, with the build output cached.
---

The Angular plugin gives every package with an `angular.json` a `build` and `dev` task, and a `test` task when one of its projects has a `test` target, run through the Angular CLI.

## Add it

```sh
axle add angular
```

This writes it into the root `axle.toml`:

```toml
[plugins.angular]
source = "npm:@axle-rs/plugin-angular@1.0.0"
hash = "sha256-…"
```

## Tasks

A package or project with an `angular.json` in its folder gets:

| Task    | Command                 | Settings                                                     |
| ------- | ----------------------- | ------------------------------------------------------------ |
| `build` | `ng build`              | `outputs` each project's output folder                       |
| `dev`   | `ng serve`              | `persistent`, ready when Angular prints its `Local:` address |
| `test`  | `ng test --watch=false` | `outputs` `coverage`                                         |

Each command runs through the repository's package manager, such as `pnpm exec ng build`, so it uses the version the package installs.

The output folders are read from `angular.json`: the `outputPath` of each project's `build` target, as a folder or as `{ "base": … }`, and `dist/<project>` when it has none. A folder outside the package is stored with `{root}/` when it's inside the repository. When one can't be read, the plugin leaves `outputs` out and Axle [finds the outputs](/docs/reference/cache/#outputs) the build writes itself.

`test` runs once rather than watching, so it ends and its result can be cached. A workspace made without tests has no `test` target, and gets no `test` task.

## Scripts the repository already has

A package's own script wins. When its `package.json` has a script with a task's name that runs something else, such as `"build": "ng build --configuration staging"`, the plugin leaves that task alone and Axle runs the script. A script that only runs the same command, such as `ng build`, is replaced by the plugin's task, which runs the same command and adds its settings. The repository's `axle.toml` changes a task as it would any other, and wins over the plugin.

## Generators

Each runs in the [Generate form](/docs/getting-started/editor-integration/) or with [`axle generate`](/docs/reference/generate/).

`angular:app` makes an app in `apps` with standalone components, the router, and unit tests with Vitest unless `test` is `false`:

```sh
axle generate angular:app web --set styling=scss
```

`styling` is `css`, the default, or `scss` for Sass. The app builds with `@angular/build`, and uses TypeScript 6.0, which Angular 22 needs. Its `ng serve` port is the first from 4200 that no other Angular app in the repository uses, so `axle run dev` can start them all.

`angular:library` makes a library in `packages`, built with `ng-packagr` into `dist`:

```sh
axle generate angular:library @acme/ui
```

Its `package.json` points `module` and `typings` at what `ng-packagr` builds, such as `dist/fesm2022/acme-ui.mjs`, so an app that depends on it imports it once it's built; `build` waits for its dependencies' `build`.

`angular:component` writes a standalone component in its own folder, with its template, styles and test:

```sh
axle generate angular:component date-picker --set package=web
```

Its name is in kebab-case: `date-picker` makes the `DatePicker` class and the `app-date-picker` selector. `prefix` changes `app`, and `directory` changes `src/app`.

`angular:service` writes a service provided in the root injector, with its test:

```sh
axle generate angular:service cart --set package=web
```

## Settings

| Setting | Default   | Meaning                                                |
| ------- | --------- | ------------------------------------------------------ |
| `build` | `"build"` | the name of the build task, or `false` to leave it out |
| `dev`   | `"dev"`   | the name of the dev server task, or `false`            |
| `test`  | `"test"`  | the name of the test task, or `false`                  |

```toml
[plugins.angular]
source = "npm:@axle-rs/plugin-angular@1.0.0"
hash = "sha256-…"
dev = "start"
test = false
```

The plugin's answers are kept until an `angular.json`, a `package.json`, `pnpm-workspace.yaml` or a lockfile changes.
