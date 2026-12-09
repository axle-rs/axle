# @axle-rs/plugin-biome

Biome support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds `lint` and `check` tasks to the packages that have a Biome config, each run through the repository's package manager. It ships the `biome:setup` generator, in [generators](generators). The [Biome page](https://axlers.dev/docs/official-plugins/biome/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-biome test
pnpm --filter @axle-rs/plugin-biome build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
