# @axle-rs/plugin-typescript

TypeScript support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds a `typecheck` task to the packages that use TypeScript, and a `build` task where the build script runs `tsc`, each run through the repository's package manager. It ships the `typescript:app`, `typescript:library` and `typescript:setup` generators, in [generators](generators). The [TypeScript page](https://axlers.dev/docs/official-plugins/typescript/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-typescript test
pnpm --filter @axle-rs/plugin-typescript build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
