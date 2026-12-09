# @axle-rs/plugin-vue

Vue support for [Axle](https://axlers.dev). It has no code of its own: it ships the `vue:app`, `vue:library`, `vue:component` and `vue:composable` generators, in [generators](generators), which `axle generate` and the editors' Generate form run. The [Vue page](https://axlers.dev/docs/official-plugins/vue/) explains how to use them.

```sh
pnpm --filter @axle-rs/plugin-vue test
```

The tests run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin.

Licensed under MIT or Apache-2.0, at your option.
