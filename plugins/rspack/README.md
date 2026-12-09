# @axle-rs/plugin-rspack

Rspack support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds `build` and `dev` tasks to the packages that use Rspack, each run through the repository's package manager. The [Rspack page](https://axlers.dev/docs/official-plugins/rspack/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-rspack test
pnpm --filter @axle-rs/plugin-rspack build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
