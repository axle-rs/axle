# axle-plugin

Runs plugins: separate programs, written in any language, that Axle starts and talks to in JSON-RPC 2.0 over standard input and output.

- `Manifest` is a plugin's `axle-plugin.toml`: its name, protocol, command and the folder of generators it ships for `axle generate`.
- `ask` reads a plugin's `axle-plugin.toml`, starts its command, asks it for the projects it finds with the lockfiles their versions came from, the tasks it adds and the dependencies it finds, and checks the answers.
- `migrate` asks a plugin that can `migrate` for its settings as its current version reads them, for `axle migrate`.
- `upgrade` asks a plugin that can `upgrade` for the files that move the projects using its tool to the version it supports, and a line for each change, for `axle migrate --upgrade`.
- `Session` is a plugin started for one `axle run`: its before hook, every run event, its report and its after hook.
- `Batch` is a plugin that runs tasks of many projects together: started the first time a batch needs it, kept for the run, with another started when two batches run at once, and stopped with it. It passes on each line a task prints and returns each task's exit code.
- Answers are kept in `.axle/plugins/<name>.json` with a hash of the files the plugin says it reads, its settings, its own files and the projects Axle knows, so a plugin only runs when one of them changes.
- `Source` reads where a plugin is: a folder, an npm package or an address. `download` fetches a plugin from npm or an address and works out its hash, for `axle add`, and `locate` finds a downloaded plugin in the store or fetches it, refusing one whose SHA-256 differs from the hash in `axle.toml` before anything of it is unpacked. An archive is refused if it names a file outside the plugin's folder or unpacks to more than 1 GiB; links in it are left out, and programs keep their executable bit.
- Every request has a time limit. A plugin that exits, hangs or prints something that isn't the protocol is stopped with every process it started, and the error shows the end of its standard error. Messages to a plugin are written from a thread of their own, so a slow plugin never holds up a run.

The engine loads plugins while it reads the repository; see [docs/design/08-plugins.md](../../docs/design/08-plugins.md) and the protocol on the website.
