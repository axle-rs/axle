# @axle-rs/plugin-svelte

Svelte support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds `build`, `dev`, `preview` and `typecheck` tasks to SvelteKit apps, each run through the repository's package manager. It ships the `svelte:app`, `svelte:library`, `svelte:component` and `svelte:route` generators, in [generators](generators). The [Svelte page](https://axlers.dev/docs/official-plugins/svelte/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-svelte test
pnpm --filter @axle-rs/plugin-svelte build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
