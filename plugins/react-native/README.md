# @axle-rs/plugin-react-native

React Native support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds `dev` and `export` tasks to the packages that use React Native, each run through the repository's package manager. It ships the `react-native:screen` and `react-native:component` generators, in [generators](generators). The [React Native page](https://axlers.dev/docs/official-plugins/react-native/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-react-native test
pnpm --filter @axle-rs/plugin-react-native build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
