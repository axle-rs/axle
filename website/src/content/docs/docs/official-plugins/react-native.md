---
title: React Native
description: Start Metro for every React Native and Expo app, and cache Expo exports.
---

The React Native plugin gives every Expo app a `dev` and an `export` task, and every other React Native app a `dev` task.

## Add it

```sh
axle add react-native
```

This writes it into the root `axle.toml`:

```toml
[plugins.react-native]
source = "npm:@axle-rs/plugin-react-native@1.0.0"
hash = "sha256-…"
```

## Tasks

A package is an Expo app when it depends on `expo`, and a React Native app when it depends on `react-native` without `expo`. It gets:

| Task     | Command              | Settings                                                                                                  |
| -------- | -------------------- | --------------------------------------------------------------------------------------------------------- |
| `dev`    | `expo start`         | Expo apps: `persistent`, ready when Metro listens on port 8081, with the `EXPO_` variables passed through |
| `export` | `expo export`        | Expo apps: `outputs` `dist`                                                                               |
| `dev`    | `react-native start` | React Native apps: `persistent`, ready when Metro listens on port 8081                                    |

Each command runs through the repository's package manager, such as `pnpm exec expo start`, so it uses the version the package installs.

Axle already hashes the `EXPO_PUBLIC_` variables an Expo app reads, since they are written into the exported bundle. Native builds for iOS and Android stay in the app's own scripts.

## Scripts the repository already has

A package's own script wins. When its `package.json` has a script with a task's name that runs something else, such as `"dev": "expo start --dev-client"`, the plugin leaves that task alone and Axle runs the script. A script that only runs the same command is replaced by the plugin's task, which runs the same command and adds its settings. The repository's `axle.toml` changes a task as it would any other, and wins over the plugin.

## Generators

Each runs in the [Generate form](/docs/getting-started/editor-integration/) or with [`axle generate`](/docs/reference/generate/). The [React plugin](/docs/official-plugins/react/)'s `react:native-app` makes the app itself.

`react-native:screen` writes a screen for Expo Router, which reads the route's dynamic segments with `useLocalSearchParams`:

```sh
axle generate react-native:screen --set app=mobile --set "route=posts/[id]"
```

`directory` is `app`, the default, or `src/app`. With `app`, an app that keeps its routes in `src/app`, as create-expo-app makes it, gets the screen there.

`react-native:component` writes a component styled with `StyleSheet`, with a test with React Native Testing Library unless `test` is `false`:

```sh
axle generate react-native:component Avatar --set package=mobile
```

It goes in `components`, or in `src/components` when the package keeps its code in `src`. When the package doesn't test with Jest yet, the generator adds Jest with the `jest-expo` preset, which leaves `e2e` out, React Native Testing Library and a `test` script. The test imports `it` and `expect` from `@jest/globals`.

## Settings

| Setting  | Default    | Meaning                                                |
| -------- | ---------- | ------------------------------------------------------ |
| `dev`    | `"dev"`    | the name of the Metro task, or `false` to leave it out |
| `export` | `"export"` | the name of the Expo export task, or `false`           |

```toml
[plugins.react-native]
source = "npm:@axle-rs/plugin-react-native@1.0.0"
hash = "sha256-…"
export = "bundle"
```

The plugin's answers are kept until an `app.json` or `app.config.*`, a `package.json`, `pnpm-workspace.yaml` or a lockfile changes.
