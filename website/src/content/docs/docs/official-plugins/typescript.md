---
title: TypeScript
description: Type-check every package with a tsconfig.json, and build those whose build script runs tsc, cached until a source file or tsconfig changes.
---

The TypeScript plugin gives every package with a `tsconfig.json` a `typecheck` task, so type errors are found in every package, in parallel, and a package whose files haven't changed is skipped.

## Add it

```sh
axle add typescript
```

This writes it into the root `axle.toml`:

```toml
[plugins.typescript]
source = "npm:@axle-rs/plugin-typescript@1.0.0"
hash = "sha256-…"
```

## Tasks

A package or project with a `tsconfig.json` in its folder gets:

| Task        | Command        | Settings                                                                               |
| ----------- | -------------- | -------------------------------------------------------------------------------------- |
| `typecheck` | `tsc --noEmit` | `inputs` the package's files and every `tsconfig*.json` at the root, `outputs` nothing |
| `build`     | `tsc`          | the same `inputs`, `outputs` the `outDir` and `*.tsbuildinfo`                          |

A library built with the TypeScript compiler alone gets `build` only when its `build` script is `tsc`, `tsc -p .`, `tsc --project .`, `tsc -p tsconfig.json` or `tsc -p tsconfig.build.json`, as `axle generate package` writes it, and its `tsconfig.json` sets `outDir` to a plain string. The plugin then takes the script over, so the build is cached and its output restored. A build script that runs anything else, or a `tsconfig.json` that gets `outDir` from the config it extends, keeps the script as it is.

When the package's `tsconfig.json` lists `references`, as Vite's apps do with only `"files": []` of their own, `typecheck` is `tsc -b --noEmit`, which checks each referenced project; plain `tsc --noEmit` would check nothing there.

Each command runs through the repository's package manager, such as `pnpm exec tsc --noEmit`, so it uses the version the package installs.

The root's `tsconfig*.json` files are inputs since packages usually extend a shared one, such as `tsconfig.base.json`. The task waits for `typecheck` in the packages it depends on, as every task does by default, so their errors show first.

## Scripts the repository already has

A package's own script wins. When its `package.json` has a script with a task's name that runs something else, such as `"typecheck": "vue-tsc --noEmit"`, the plugin leaves that task alone and Axle runs the script. A package with any script that checks its types with its framework's own tool, `svelte-check`, `vue-tsc`, `astro check` or `nuxt typecheck`, gets no `typecheck` task, since `tsc` can't read its `.svelte`, `.vue` or `.astro` files. A script that only runs the same command, `tsc --noEmit`, `tsc --noEmit -p .`, `tsc -p . --noEmit` or `tsc -b --noEmit`, is replaced by the plugin's task, which runs the same command and adds its settings. The repository's `axle.toml` changes a task as it would any other, and wins over the plugin.

## Generators

Each runs in the [Generate form](/docs/getting-started/editor-integration/) or with [`axle generate`](/docs/reference/generate/).

`typescript:library` makes a library in `packages`, with its types, which the repository's packages import:

```sh
axle generate typescript:library @acme/utils --set bundler=tsdown
```

`bundler` is `tsdown`, the default, `tsc`, `rollup`, `esbuild` or `vite`. Each but tsdown writes the types with `tsc`. `test` is `true`, the default, for a test with Vitest, or `false`.

`typescript:app` makes a Node.js app in `apps`, run with `tsx` while you work on it and bundled with esbuild:

```sh
axle generate typescript:app api --set framework=express
```

`framework` is `node`, the default, for a program, or `express` for an HTTP server, tested with Supertest.

`typescript:setup` adds TypeScript to a package that doesn't have it yet: a `tsconfig.json`, a `typecheck` script and the `typescript` package:

```sh
axle generate typescript:setup --set package=web --set environment=browser
```

`environment` is `node`, the default, or `browser`.

## Settings

| Setting     | Default       | Meaning                                          |
| ----------- | ------------- | ------------------------------------------------ |
| `typecheck` | `"typecheck"` | the name of the task, or `false` to leave it out |
| `build`     | `"build"`     | the name of the build task, or `false`           |

```toml
[plugins.typescript]
source = "npm:@axle-rs/plugin-typescript@1.0.0"
hash = "sha256-…"
typecheck = "types"
```

The plugin's answers are kept until a `tsconfig.json`, a `package.json`, `pnpm-workspace.yaml` or a lockfile changes.
