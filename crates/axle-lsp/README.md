# axle-lsp

The language server for `axle.toml`, behind `axle lsp`. It checks the unsaved text with the same code a run uses, and completes keys, values, task names and package names, shows what a key does and what a task runs, and goes from a task reference to its script. It runs on [`lsp-server`](https://crates.io/crates/lsp-server) with one thread reading messages, and reads the repository again when a `package.json` or `axle.toml` is saved. The [website](https://axlers.dev/docs/reference/lsp/) says how editors use it.
