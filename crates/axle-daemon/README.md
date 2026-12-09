# axle-daemon

The server behind `axle daemon`, which keeps the repository loaded for an editor and tells it when files change.

`serve(root, ignore, input, output, answers)` reads JSON-RPC 2.0 messages from `input`, one per line, and writes the replies to `output`. `list` and `rehearse` go to an `Answers`, which the `axle` command gives with the same code as `axle list --json` and `axle run --dry=json`; `shutdown` is answered with `null`, and `exit` or the end of the input stops it. It watches the repository with `axle-filewatch` and sends a `changed` notification with each batch of changed files, empty when the system dropped events, and tells the `Answers` about them before the next question, so they can load the repository again.

See [docs/design/09-watch-mode.md](../../docs/design/09-watch-mode.md#the-daemon) and the [reference](../../website/src/content/docs/docs/reference/daemon.md).
