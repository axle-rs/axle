# @axle-rs/plugin-storybook

Storybook support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds `build-storybook` and `storybook` tasks to the packages that use Storybook, each run through the repository's package manager, and ships the `storybook:setup` and `storybook:story` generators, in [generators](generators). The [Storybook page](https://axlers.dev/docs/official-plugins/storybook/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-storybook test
pnpm --filter @axle-rs/plugin-storybook build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
