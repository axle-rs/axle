# axle-cli

The `axle` command: reads the arguments, picks each setting from a flag, an `AXLE_*` variable or `axle.toml`, and prints the results. The work itself lives in the other crates.

For `axle run`, it puts the pieces of `axle-engine` together: it loads the repository, plans the tasks, hashes them, runs the before hooks, and hands the plan to `axle-run` with the cache attached. Then it prints the summary, writes the report and the page that shows it, the profile and the log file, sends the run's trace to an OpenTelemetry collector when one is set, and runs the after hooks. With a `[proxy]` and a persistent task, `axle run` and `axle watch` start `axle-proxy` before the tasks.

`axle watch` does the same once. Then, for each batch of changed files from `axle-filewatch`, it loads the repository again, lets `axle-engine` choose the tasks that are out of date, or with `axle exec --watch` the packages the change reaches, and runs them. Each run has its own thread, so a new change can stop it while persistent tasks keep running in the first.

Every other command has a small module here that asks `axle-engine` or `axle-query` for the answer and prints it as text or JSON. A few do a little more:

- `axle daemon` hands `axle-daemon` the answers to an editor's questions, from the same code as `axle list --json` and `axle run --dry=json`.
- `axle mcp` hands `axle-mcp` a `Program` that runs its own executable for each tool call.
- `axle graph` puts its HTML page together from the files in `graph`, and the run page from those in `inspector`, through `page`.
- `axle generate` asks for the values it is missing in the terminal.
- `axle info` asks Node.js and Git for their versions.
- `axle docs` searches an index of the website's pages that `build.rs` writes from `website/src/content/docs` when the crate is built.
- `axle completion` has `clap_complete` write a shell's completion script from the arguments.
