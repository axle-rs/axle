# axle-plugin-cargo

Rust support for [Axle](https://axlers.dev), written in Rust and run with `cargo run`. It finds the crates of Cargo workspaces and standalone crates with `cargo metadata`, the dependencies between them, and the versions each uses from `Cargo.lock`, and gives each a `build`, `test`, `lint` and `format` task, run as `cargo <command> -p <crate>`, or the tasks its settings list. It ships the `cargo:app` and `cargo:library` generators, in [generators](generators). The [Cargo page](https://axlers.dev/docs/official-plugins/cargo/) explains how to use it.

It needs nothing beyond Rust's standard library, so the first start compiles it in a few seconds and later starts take a fraction of one. It has its own workspace and `Cargo.lock`, outside Axle's. Its tests use `cargo test`:

```sh
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

`pnpm test` and `pnpm lint` at the repository's root run them too, and `cargo test -p axle-cli --test cargo_plugin` builds and tests a Cargo workspace with it.

Licensed under MIT or Apache-2.0, at your option.
