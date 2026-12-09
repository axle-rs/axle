# @axle-rs/plugin-react

React support for [Axle](https://axlers.dev). It has no code of its own: it ships the `react:app`, `react:native-app`, `react:library`, `react:component`, `react:hook` and `react:context` generators, in [generators](generators), which `axle generate` and the editors' Generate form run. The [React page](https://axlers.dev/docs/official-plugins/react/) explains how to use them.

```sh
pnpm --filter @axle-rs/plugin-react test
```

The tests run the real `axle` binary, which `cargo build` makes, on a repository that lists the plugin.

Licensed under MIT or Apache-2.0, at your option.
