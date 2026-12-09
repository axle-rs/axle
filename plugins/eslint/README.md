# @axle-rs/plugin-eslint

ESLint support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It gives every package with a flat config, `eslint.config.*`, a `lint` task, `eslint .`, run through the repository's package manager, that reads the package's files and the root config and writes nothing, so it's cached per package. It ships the `eslint:setup` generator, in [generators](generators). The [ESLint page](https://axlers.dev/docs/official-plugins/eslint/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-eslint test
pnpm --filter @axle-rs/plugin-eslint build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
