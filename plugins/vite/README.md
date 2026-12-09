# @axle-rs/plugin-vite

Vite support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It gives every package with a `vite.config.*` a `build` task, `vite build`, with the output folder it reads from the config as its outputs, and persistent `dev` and `preview` tasks, each run through the repository's package manager. A library, whose config sets `build.lib`, gets only `build`. The [Vite page](https://axlers.dev/docs/official-plugins/vite/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-vite test
pnpm --filter @axle-rs/plugin-vite build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
