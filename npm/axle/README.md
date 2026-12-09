# @axle-rs/axle

[Axle](https://axlers.dev) is the build tool for monorepos. Fast, cached builds. One binary, zero config. This package installs the prebuilt `axle` binary for your system, so you don't need Rust.

```sh
pnpm add -D @axle-rs/axle
pnpm exec axle --version
```

With npm, Yarn, Bun, nub or aube, use `npm install -D`, `yarn add -D`, `bun add --dev`, `nub add -D` or `aube add -D`, then `npx axle`, `yarn axle`, `bunx axle`, `nubx axle` or `aube exec axle`.

It also ships `axle.schema.json`, so editors complete and check `axle.toml`: put `#:schema ./node_modules/@axle-rs/axle/axle.schema.json` at the top of the file.

For tools that read `axle run --json`, it ships `events.schema.json`, a JSON Schema of every event.

Licensed under MIT or Apache-2.0, at your option.
