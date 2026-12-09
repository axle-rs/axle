---
title: Vue
description: Generate Vue apps with Vite, Nuxt or Rsbuild, libraries, components and composables.
---

The Vue plugin ships generators for Vue apps, libraries, components and composables. It has no tasks of its own: a Vue app's tasks come from the plugin of its framework or bundler, such as [Vite](/docs/official-plugins/vite/), [Nuxt](/docs/official-plugins/nuxt/) or [Rsbuild](/docs/official-plugins/rsbuild/).

## Add it

```sh
axle add vue
```

This writes it into the root `axle.toml`:

```toml
[plugins.vue]
source = "npm:@axle-rs/plugin-vue@1.0.0"
hash = "sha256-…"
```

## Generators

Each runs in the [Generate form](/docs/getting-started/editor-integration/) or with [`axle generate`](/docs/reference/generate/).

`vue:app` makes an app in `apps`, and links it to the repository's config packages, if it has them:

```sh
axle generate vue:app web --set framework=vite --set router=true
```

| Variable    | What it is                                                                            |
| ----------- | ------------------------------------------------------------------------------------- |
| `name`      | the app's name in `package.json`                                                      |
| `framework` | `vite`, the default, `nuxt` or `rsbuild`                                              |
| `router`    | for Vite and Rsbuild, `true`, the default, for Vue Router, or `false`                 |
| `styling`   | `none`, the default, or `tailwind` for Tailwind CSS                                   |
| `test`      | `true`, the default, for a component test with Vitest and Testing Library, or `false` |
| `telemetry` | for Nuxt, `true` to share anonymous usage data with Nuxt, or `false`, the default     |

`vue:library` makes a component library in `packages`, which the repository's apps import, with Vue as a peer dependency:

```sh
axle generate vue:library @acme/ui --set bundler=vite
```

`bundler` is `vite`, the default, with `vue-tsc` for the types, or `tsdown` with `unplugin-vue`. `test` is `true`, the default, or `false`.

`vue:component` writes a single-file component with `<script setup lang="ts">`, with its test unless `test` is `false`:

```sh
axle generate vue:component DatePicker --set package=@acme/ui
```

It goes in `src/components`, or the `directory` you give.

`vue:composable` writes a composable that keeps a `ref`, with its test:

```sh
axle generate vue:composable useCounter --set package=@acme/ui
```

Its name starts with `use`, and it goes in `src/composables`, or the `directory` you give.
