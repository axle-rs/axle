# @axle-rs/plugin-cypress

Cypress support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds `e2e`, `e2e:open` and `component` tasks to the packages that use Cypress, each run through the repository's package manager. It ships the `cypress:setup` and `cypress:test` generators, in [generators](generators). The [Cypress page](https://axlers.dev/docs/official-plugins/cypress/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-cypress test
pnpm --filter @axle-rs/plugin-cypress build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
