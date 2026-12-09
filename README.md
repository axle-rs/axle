<p align="center">
    <img src="website/src/assets/wordmark.svg" width="300" height="96" alt="Axle">
</p>

<h2 align="center">The build tool for monorepos.</h2>

<p align="center">Fast, cached builds. One binary, zero config.</p>

<p align="center">
    <a href="https://github.com/axle-rs/axle/actions/workflows/ci.yml"><img src="https://github.com/axle-rs/axle/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="https://www.npmjs.com/package/@axle-rs/axle"><img src="https://img.shields.io/npm/v/@axle-rs/axle" alt="npm"></a>
    <a href="https://marketplace.visualstudio.com/items?itemName=axle-rs.axle"><img src="https://vsmarketplacebadges.dev/version-short/axle-rs.axle.svg?label=VS%20Code&color=fe7d37" alt="VS Code"></a>
    <a href="https://open-vsx.org/extension/axle-rs/axle"><img src="https://img.shields.io/open-vsx/v/axle-rs/axle?label=Open%20VSX" alt="Open VSX"></a>
    <a href="https://plugins.jetbrains.com/plugin/37119-axle?noRedirect=true"><img src="https://img.shields.io/jetbrains/plugin/v/37119?label=JetBrains" alt="JetBrains"></a>
    <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="License"></a>
</p>

Axle reads the workspace you already have, whether you use pnpm, npm, Yarn, Bun, nub or aube, and runs its scripts in dependency order, in parallel. With `--affected`, it runs them only in the packages a change touches, and a task whose inputs haven't changed comes back from the cache instead of running again. There is nothing to configure.

## Install

Add Axle to a repository you have:

```sh
pnpm dlx @axle-rs/axle init
```

Or start a new monorepo with it set up:

```sh
pnpm create axle
```

npm, Yarn, Bun, nub and aube work the same way; the [installation page](https://axlers.dev/docs/getting-started/installation/) shows each, and how to download a binary instead. Then run every package's `build` in dependency order, with the cache:

```sh
pnpm axle run build
```

## Documentation

The user documentation is the website, [axlers.dev](https://axlers.dev), and its pages live in [`website/src/content/docs`](website/src/content/docs):

- [Introduction](website/src/content/docs/docs/index.md)
- [Commands and settings](website/src/content/docs/docs/reference/index.md)
- [Changelog](CHANGELOG.md)

For working on Axle itself:

- [Architecture](docs/architecture.md): the crates and packages, and what each does
- [Testing](docs/testing.md): where tests go, how to run them, and the speed budgets
- [Distribution](docs/distribution.md): how Axle reaches its users
- [Designs](docs/design): the decisions behind each part

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) explains how to set up the repository and make a change. Please report security problems privately, as described in [SECURITY.md](SECURITY.md).

## License

Axle is licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT License](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Axle by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
