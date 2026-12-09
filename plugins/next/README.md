# @axle-rs/plugin-next

Next.js support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds `build`, `dev` and `start` tasks to the packages that use Next.js, each run through the repository's package manager, moves them to Next.js 16 for `axle migrate --upgrade`, and ships the `next:page`, `next:layout`, `next:route-handler` and `next:server-action` generators, in [generators](generators). The [Next.js page](https://axlers.dev/docs/official-plugins/next/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-next test
pnpm --filter @axle-rs/plugin-next build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
