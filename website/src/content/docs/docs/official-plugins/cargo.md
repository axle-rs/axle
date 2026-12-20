---
title: Rust
description: Build, test and lint the crates of Cargo workspaces alongside the rest of a repository.
---

The Cargo plugin lets Axle see the Rust crates in a repository, so they build, test and lint in the same run as everything else, in dependency order, from the cache when nothing changed. It's written in Rust and runs with `cargo`, which every repository it serves already has.

## Add it

```sh
axle add cargo
```

This writes it into the root `axle.toml`:

```toml
[plugins.cargo]
source = "npm:@axle-rs/plugin-cargo@1.0.0"
hash = "sha256-…"
```

It needs `cargo` on the `PATH`. The first time it starts, Cargo compiles it, which takes a few seconds; it uses only Rust's standard library, so nothing is downloaded.

A repository with no JavaScript needs no `package.json`: the `axle.toml` at its root, the one that lists the plugin, is what Axle finds it by.

## What it finds

The plugin asks `cargo metadata` about every Cargo workspace in the repository, each `Cargo.toml` with a `[workspace]` table, and about every crate outside a workspace. Each member of a workspace is a project, named after its package, and `axle list` shows them with the kind `plugin`. Crates inside a workspace's folder that aren't its members, such as those it excludes, are left out, and so are files Git ignores, folders named `target`, `node_modules` and `.git`, a crate at the root of the repository and a folder that is already a package.

A crate depends on another crate the plugin found when it names it under `[dependencies]` or `[build-dependencies]` with a `path`, or through `workspace = true`, so its tasks wait for that crate's. `[dev-dependencies]` don't count as dependencies, since Cargo lets two crates use each other in their tests, but the tasks that compile tests still read those crates' files.

## Versions and the cache

The plugin reads the versions each crate uses from its workspace's `Cargo.lock`, through every dependency of its dependencies, and Axle hashes them like a JavaScript lockfile. A new version of a crate from crates.io or Git misses the cache of the crates that use it and no others. `Cargo.lock` itself isn't among the files any task reads, even one in a standalone crate's own folder, so the first build that writes it doesn't change its own inputs, and `--affected` counts a change to it against every crate.

Each task reads its crate's files, the files of the crates it depends on, the workspace's `Cargo.toml`, and any `.cargo/config.toml` and `rust-toolchain.toml` from the crate's folder up to the root. `RUSTFLAGS`, `RUSTDOCFLAGS`, `RUSTUP_TOOLCHAIN` and the `CARGO_BUILD_*` and `CARGO_PROFILE_*` variables change a task's hash, and tasks also get `CARGO_HOME`, `RUSTUP_HOME`, `CARGO_TARGET_DIR` and Cargo's network and registry settings.

Axle caches each task's result and output, not `target`. Cargo's `target` folder holds what it compiled for every crate of the workspace together, and Cargo already knows what in it is out of date, so a task Axle runs again is quick. A task from the cache doesn't run Cargo at all.

The plugin's answers are kept until a `Cargo.toml`, `Cargo.lock` or `.gitignore` changes.

## Tasks

Each crate gets four tasks:

| Task     | Command                   | Settings                                              |
| -------- | ------------------------- | ----------------------------------------------------- |
| `build`  | `cargo build -p <crate>`  |                                                       |
| `test`   | `cargo test -p <crate>`   |                                                       |
| `lint`   | `cargo clippy -p <crate>` |                                                       |
| `format` | `cargo fmt -p <crate>`    | `cache = false`, since it rewrites the files it reads |

`tasks` in the plugin's settings adds tasks or changes them for every crate. A task is the Cargo command and its arguments, which the plugin runs with `-p <crate>` after the command's name, a table with that command in `run` and any [task settings](/docs/reference/configuration/#tasks), or `false` to leave it out:

```toml
[plugins.cargo]
source = "npm:@axle-rs/plugin-cargo@1.0.0"
hash = "sha256-…"
tasks = { lint = "clippy --all-targets -- -D warnings", doc = { run = "doc --no-deps", cache = false }, build = false }
```

A project's own `axle.toml` and the root one change them as they would any task, and win over the plugin.

The tasks don't run in [batches](/docs/reference/plugins/#batch-mode). One `cargo test -p a -p b` would be quicker than two, but Cargo turns on the features both crates ask for when it builds them together, so a crate could pass in a batch and fail on its own, and Axle would cache the wrong result. Cargo lets one command at a time use a `target` folder, so Axle's tasks of one workspace take turns, each using every core.

## Generators

Each runs in the [Generate form](/docs/getting-started/editor-integration/) or with [`axle generate`](/docs/reference/generate/).

`cargo:app` makes a binary crate in `apps`, and `cargo:library` makes a library crate in `packages`, each in a folder named after it, with a test:

```sh
axle generate cargo:app server
axle generate cargo:library parser
```

Both use the 2024 edition. Outside a Cargo workspace, each gets its own `Cargo.lock`, so its builds are reproducible and leave nothing new for Git. To build them together, add them to the `members` of the repository's Cargo workspace; generated inside one, a crate gets no `Cargo.lock` of its own, since the workspace's covers it.
