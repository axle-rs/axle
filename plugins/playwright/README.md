# @axle-rs/plugin-playwright

Playwright support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It gives every package with a `playwright.config.*` an `e2e` task, `playwright test`, run through the repository's package manager, with its report and results folders, read from the config, as outputs. The task isn't cached unless its settings say so, since end-to-end tests depend on more than their files. It ships the `playwright:setup` and `playwright:test` generators, in [generators](generators). The [Playwright page](https://axlers.dev/docs/official-plugins/playwright/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-playwright test
pnpm --filter @axle-rs/plugin-playwright build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
