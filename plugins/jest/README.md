# @axle-rs/plugin-jest

Jest support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It gives every package with a `jest.config.*`, or a `jest` key in its `package.json`, a `test` task, `jest`, with `coverage/**` as its outputs, run through the repository's package manager. It ships the `jest:setup` and `jest:test` generators, in [generators](generators). The [Jest page](https://axlers.dev/docs/official-plugins/jest/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-jest test
pnpm --filter @axle-rs/plugin-jest build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
