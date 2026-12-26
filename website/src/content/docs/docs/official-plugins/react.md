---
title: React
description: Generate React apps, React Native apps, libraries, components, contexts and hooks.
---

The React plugin ships generators for React apps, React Native apps, libraries, components, contexts and hooks. It has no tasks of its own: a React app's tasks come from the plugin of its framework or bundler, such as [Vite](/docs/official-plugins/vite/) or [Next.js](/docs/official-plugins/next/).

## Add it

```sh
axle add react
```

This writes it into the root `axle.toml`:

```toml
[plugins.react]
source = "npm:@axle-rs/plugin-react@1.0.0"
hash = "sha256-…"
```

## Generators

Each runs in the [Generate form](/docs/getting-started/editor-integration/) or with [`axle generate`](/docs/reference/generate/).

`react:app` makes an app in `apps`, and links it to the repository's config packages, if it has them:

```sh
axle generate react:app web --set framework=vite --set routing=react-router
```

| Variable    | What it is                                                                                                                                                  |
| ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `name`      | the app's name in `package.json`                                                                                                                            |
| `framework` | `vite`, the default, `next`, `react-router` for React Router's framework mode, with a route for each file in `app/routes`, `rsbuild`, `rspack` or `webpack` |
| `routing`   | for the bundlers, `react-router`, the default, `tanstack-router` or `none`                                                                                  |
| `src`       | for Next.js, `true` to keep the app folder in `src`, or `false`, the default, as `create-next-app` does                                                     |
| `styling`   | `css-modules`, the default, `tailwind` or `none`                                                                                                            |
| `test`      | `true`, the default, for a test with Vitest and Testing Library, or `false`                                                                                 |
| `e2e`       | `true` for end-to-end tests with Playwright                                                                                                                 |

With `e2e`, Playwright downloads its browsers once on each computer: run `playwright install` through the package manager, such as `pnpm exec playwright install`. A Next.js app gets the `AGENTS.md` that `next dev` would otherwise write on its first start, and an `axle.toml` that runs `typecheck` after `build`, since Next.js writes its route types as it builds.

`react:native-app` makes an app with Expo and Expo Router, with a test with Jest and React Native Testing Library unless `test` is `false`:

```sh
axle generate react:native-app mobile
```

It uses the versions of React, React Native Screens and TypeScript that its Expo SDK expects, so `expo install --check` finds nothing to update. The [React Native plugin](/docs/official-plugins/react-native/) adds screens and components to it.

`react:library` makes a component library in `packages`, which the repository's apps import, with React as a peer dependency:

```sh
axle generate react:library @acme/ui --set bundler=tsdown
```

`bundler` is `tsdown`, the default, `vite` or `rollup`; with the last two, `tsc` writes the types. `test` is `true`, the default, or `false`.

`react:component` writes a component, with its test and styles if you like:

```sh
axle generate react:component DatePicker --set package=ui --set styles=css-modules
```

| Variable    | What it is                                                                                 |
| ----------- | ------------------------------------------------------------------------------------------ |
| `name`      | the component's name, in PascalCase                                                        |
| `package`   | the package it goes in                                                                     |
| `styles`    | `none`, the default, or `css-modules` for a `.module.css` file beside it                   |
| `test`      | `true`, the default, for a test with Vitest and Testing Library, or `false`                |
| `nested`    | `true` to put its files in a folder named after it, with an `index.ts`; `false` by default |
| `directory` | the components' folder in the package, `src/components` unless you give another            |

`react:hook` writes a hook that starts from `useState`, with its test unless `test` is `false`:

```sh
axle generate react:hook useToggle --set package=ui
```

Its name starts with `use`, and it goes in `src/hooks`, or the `directory` you give.

`react:context` writes a context with its provider and the hook that reads it with React's `use`:

```sh
axle generate react:context Theme --set package=ui
```

That writes `src/contexts/Theme.tsx`, with `ThemeProvider` and `useTheme`, and its test unless `test` is `false`.
