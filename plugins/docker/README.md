# @axle-rs/plugin-docker

Docker support for [Axle](https://axlers.dev), written in TypeScript with [`@axle-rs/plugin`](../../npm/plugin). It gives every `Dockerfile`, `<name>.Dockerfile`, `Dockerfile.<name>` and `Containerfile` in a package or project a task that builds its image after the package's `build`, tagged as its settings say. The tasks aren't cached, since a cache hit can't put an image back into Docker, unless the settings name an archive to write the image to. A Dockerfile that runs `axle prune` is built with the repository's root as its context. It ships the `docker:dockerfile` generator, in [generators](generators), which writes one. The [Docker page](https://axlers.dev/docs/official-plugins/docker/) explains how to use it.

```sh
pnpm --filter @axle-rs/plugin-docker test
pnpm --filter @axle-rs/plugin-docker build
```

The tests answer Axle in memory with sample repositories, and run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin, with a stand-in for `docker`. `pnpm build` bundles the plugin and the kit into `dist/plugin.js`, which [axle-plugin.toml](axle-plugin.toml) runs.

Licensed under MIT or Apache-2.0, at your option.
