## Axle

This repository builds with [Axle](https://axlers.dev). Run it as `{axle}`.

- Run scripts through Axle, such as `{axle} run {tasks}`, rather than with the package manager or in each package's folder. Axle first runs the tasks of the packages each one depends on, and takes unchanged results from the cache. `{axle} run web#build` runs one package's task.
- Before committing, run `{axle} run {tasks} --affected`, which checks only the packages your change affects and those that depend on them. `{axle} list --tasks` lists every task.
- `{axle} affected` shows which packages your change affects and why, and `{axle} why affected <package>` explains one.
- When a task ran instead of coming from the cache, `{axle} why miss <package>#<task>` says what changed.
- Settings live in `axle.toml`: the root one for every package, and one beside a package's `package.json` for that package alone. `{axle} show <package>` prints each task's final settings and the file and line each came from.
- `{axle} mcp` is an MCP server that answers the same questions as tools, and runs tasks.
