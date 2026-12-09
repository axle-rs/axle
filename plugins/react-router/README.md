# @axle-rs/plugin-react-router

React Router support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds `build`, `dev`, `start` and `typecheck` tasks to React Router apps, each run through the repository's package manager. It ships the `react-router:route` generator, in [generators](generators). The [React Router page](https://axlers.dev/docs/official-plugins/react-router/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-react-router test
pnpm --filter @axle-rs/plugin-react-router build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
