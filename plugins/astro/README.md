# @axle-rs/plugin-astro

Astro support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds `build`, `dev`, `preview` and `typecheck` tasks to the packages that use Astro, each run through the repository's package manager. It ships the `astro:app`, `astro:page` and `astro:component` generators, in [generators](generators). The [Astro page](https://axlers.dev/docs/official-plugins/astro/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-astro test
pnpm --filter @axle-rs/plugin-astro build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
