# @axle-rs/plugin-oxlint

Oxlint support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds a `lint` task to the packages that have an Oxlint config, each run through the repository's package manager. It ships the `oxlint:setup` generator, in [generators](generators). The [Oxlint page](https://axlers.dev/docs/official-plugins/oxlint/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-oxlint test
pnpm --filter @axle-rs/plugin-oxlint build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
