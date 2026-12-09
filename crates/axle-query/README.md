# axle-query

The one JSON model of the repository's packages, projects and tasks, and of what each task of a run waits for. `axle list --json`, `axle graph --format json` and `axle run --dry=json` print it, the editor extensions read it, and the MCP server answers with it, so a field means the same everywhere. It also holds `Graph`, the project or task graph as nodes and edges, with `layout`, which places it in layers for the SVG and the page `axle graph` draws, and `svg`. The [foundations](../../docs/design/foundations.md#json-output) say why.
