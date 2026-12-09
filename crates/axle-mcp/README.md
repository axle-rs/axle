# axle-mcp

An MCP server, so AI coding agents can ask Axle about the repository and run its tasks.

`serve(input, output, axle)` reads JSON-RPC 2.0 messages from `input`, one per line, and writes the replies to `output`. It answers `initialize`, supporting the protocol versions in `PROTOCOL_VERSIONS`, `ping`, `tools/list` and `tools/call`, and ignores notifications. Each of the six tools, `list_projects`, `show_project`, `list_tasks`, `affected`, `explain_miss` and `run_tasks`, checks its arguments and asks an `Axle` to run the matching `axle` command with `--json`; `Program` runs the executable for real, and tests give a fake. `run_tasks` first runs `axle run --dry=json` to refuse persistent tasks, then reads the events of `axle run --json` and keeps the last 200 lines of each failed task's output.

Running `axle` as a child for each call means every answer reads the repository as it is then, and nothing a task prints can reach the protocol on standard output.

See [docs/design/11-graph-explorer-and-ai-agents.md](../../docs/design/11-graph-explorer-and-ai-agents.md) and the [reference](../../website/src/content/docs/docs/reference/mcp.md).
