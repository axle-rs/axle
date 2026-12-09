# @axle-rs/plugin-vitest

Vitest support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It gives every package with a `vitest.config.*`, or a `vite.config.*` with a `test` section, a `test` task, `vitest run`, with `coverage/**` as its outputs, run through the repository's package manager. It ships the `vitest:setup` and `vitest:test` generators, in [generators](generators). The [Vitest page](https://axlers.dev/docs/official-plugins/vitest/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-vitest test
pnpm --filter @axle-rs/plugin-vitest build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
