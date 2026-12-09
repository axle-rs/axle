# @axle-rs/plugin-esbuild

esbuild support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds a `build` task to the packages that build with esbuild, each run through the repository's package manager. The [esbuild page](https://axlers.dev/docs/official-plugins/esbuild/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-esbuild test
pnpm --filter @axle-rs/plugin-esbuild build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
