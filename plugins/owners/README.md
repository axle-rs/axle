# @axle-rs/plugin-owners

The owners plugin for [Axle](https://axlers.dev): it writes `CODEOWNERS` for GitHub, GitLab or Bitbucket from the owners `axle.toml` gives each project by name, folder or tag, through `axle sync`. The [owners page](https://axlers.dev/docs/official-plugins/owners/) explains how to use it.

It's written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). From the repository's root:

```sh
pnpm --filter @axle-rs/plugin-owners test
pnpm --filter @axle-rs/plugin-owners build
```

The tests check the file it writes with the kit's testing helper, then build the plugin and run the real `axle` from `target/debug`, or `AXLE_BINARY`, on a repository. `build` bundles the plugin and the kit into `dist/plugin.js`, the file [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
