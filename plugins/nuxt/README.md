# @axle-rs/plugin-nuxt

Nuxt support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds `build`, `dev` and `preview` tasks to the packages that use Nuxt, each run through the repository's package manager. It ships the `nuxt:page` and `nuxt:server-route` generators, in [generators](generators). The [Nuxt page](https://axlers.dev/docs/official-plugins/nuxt/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-nuxt test
pnpm --filter @axle-rs/plugin-nuxt build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
