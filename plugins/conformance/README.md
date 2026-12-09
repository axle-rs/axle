# @axle-rs/plugin-conformance

The conformance plugin for [Axle](https://axlers.dev): rules every project follows, such as a README, a license, a matching `repository.directory`, required scripts and files, and no banned packages, each turned on, given a severity and limited to tags under `[plugins.conformance]`, and checked by `axle boundaries`. The [conformance page](https://axlers.dev/docs/official-plugins/conformance/) explains how to use it.

It's written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). From the repository's root:

```sh
pnpm --filter @axle-rs/plugin-conformance test
pnpm --filter @axle-rs/plugin-conformance build
```

The tests check each rule with the kit's testing helper, then build the plugin and run the real `axle` from `target/debug`, or `AXLE_BINARY`, on a repository. `build` bundles the plugin and the kit into `dist/plugin.js`, the file [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
