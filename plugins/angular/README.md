# @axle-rs/plugin-angular

Angular support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It adds `build`, `dev` and `test` tasks to the packages that use Angular, each run through the repository's package manager. It ships the `angular:app`, `angular:library`, `angular:component` and `angular:service` generators, in [generators](generators). The [Angular page](https://axlers.dev/docs/official-plugins/angular/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-angular test
pnpm --filter @axle-rs/plugin-angular build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
