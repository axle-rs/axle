# @axle-rs/plugin-rollup

Rollup support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds a `build` task to the packages that use Rollup, each run through the repository's package manager. The [Rollup page](https://axlers.dev/docs/official-plugins/rollup/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-rollup test
pnpm --filter @axle-rs/plugin-rollup build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
