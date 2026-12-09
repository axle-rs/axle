# Design: graph explorer and AI agents

Axle knows every project, task and dependency in a repository. The graph explorer lets people see that at a glance in the browser, `axle list` and `axle exec` let scripts ask for exactly the part they need, and an MCP server lets AI coding agents ask the same questions and run tasks through the Model Context Protocol (MCP).

## What the user sees

### Choosing what to list

```sh
axle list --filter "...@acme/ui" --tasks --json
axle exec --filter "./apps/*" -- npx tsc --noEmit
```

- `axle list` takes `--filter`, `--affected`, `--base` and `--head`, with the same selectors as `axle run`, and lists only the packages they choose.
- `axle list --tasks` lists tasks instead of packages, one line each with its command, or each task's fields with `--json`. Given task names, such as `axle list --tasks build test`, it lists only those.
- `axle exec <command>` runs any command in each chosen package's folder, dependencies first and in parallel up to `--concurrency`, with the output labelled as `axle run` labels it. It is never cached. `--continue` and `--json` work as for `axle run`.

### The graph in the browser

```sh
axle graph --web
axle graph build --web
axle graph --format html --output graph.html
```

- `axle graph --web` writes the project graph, or with task names the task graph, as one self-contained HTML file in `.axle/graph/` and opens it in the browser. Nothing is served and nothing leaves the machine.
- In the page: search by name, click a node to focus on it with what it depends on and what depends on it, show only one of the two, hide the rest, and zoom and pan. With `--affected`, affected nodes are highlighted and the others can be hidden.
- `--format html` and `--format svg` write the same graph as a file, to keep with a pull request or a report; `--output <file>` writes any format to a file instead of standard output. `text`, `dot`, `mermaid` and `json` are the other formats.
- Without task names, `axle graph` prints the project graph: each package or project and what it depends on.

### A run in the browser

`axle run --summarize` writes a page beside its report, built the same way as the graph's: a timeline of the tasks, their status, how long each took and the time the cache saved, with a search and a filter by status. Clicking a task shows its folder, hash, command, input files, environment variables and the tasks it waits for: what went into its hash. The page is one file with the report inside, so it can be attached to a CI run as an artifact and opened anywhere.

### AI agents

```sh
axle setup agents
axle mcp
```

- `axle mcp` is an MCP server over standard input and output, which agents start themselves. It offers these tools:

| Tool            | Answer                                                                          |
| --------------- | ------------------------------------------------------------------------------- |
| `list_projects` | the projects, as `axle list --json`, optionally narrowed by `filter`            |
| `show_project`  | one project's final settings and where each came from, as `axle show`           |
| `list_tasks`    | the tasks of a run, as `axle graph --format json`, by `tasks` and `filter`      |
| `affected`      | the projects a change affects, and why, by `base` and `head`                    |
| `explain_miss`  | why a task would run instead of coming from the cache, as `axle why miss`       |
| `run_tasks`     | runs tasks as `axle run`, and answers with each task's status and failed output |

- `run_tasks` is the only tool that changes anything. It runs with the cache and the repository's settings, never with `--force`, and returns at most the last 200 lines of each failed task's output.
- `axle setup agents` writes the MCP configuration for the common agents into the repository, so whoever opens it gets Axle's tools: `.mcp.json`, `.cursor/mcp.json`, `.vscode/mcp.json` and `.gemini/settings.json`. Files that exist keep everything else, and `--dry-run` shows the changes first. `--agent claude`, `cursor`, `vscode` or `gemini` sets up only one.
- It also writes guidance on working with Axle where each agent reads instructions: a section of the root `AGENTS.md` for Cursor, GitHub Copilot and Gemini CLI, and an Agent Skill at `.claude/skills/axle/SKILL.md` for Claude Code. Both say to run tasks with `axle run`, `--affected` before committing, how to see what a change affects, why a task missed the cache, where settings live, and that the MCP server exists, naming the repository's own launcher, such as `pnpm exec axle`, and its usual tasks. The skill says the same in more depth. Each sits between `<!-- Start of Axle's guidance, written by axle setup agents -->` and `<!-- End of Axle's guidance -->`, which later runs rewrite in place, keeping the rest of the file.
- Gemini CLI reads only `GEMINI.md` by default, so `.gemini/settings.json` gets `AGENTS.md` added to `context.fileName`, next to `GEMINI.md` or the names already there.

## How it works

- **One model.** `axle-query` turns the repository into projects, tasks and edges for every JSON answer, and has `Layout`, which places a graph's nodes for drawing. `axle-task-graph` has `select`, the package selection of `axle run`, so `axle list` chooses packages exactly as `axle run` does. `axle list`, `axle graph`, the daemon and the MCP server all answer from these.
- **Layout in Rust, once.** Nodes are placed in layers by their longest path from a node with no dependencies, then ordered within each layer to reduce crossings by the average position of their neighbours, a few passes down and up. The same layout draws the SVG and is embedded in the HTML, so the browser never computes it and the two never differ. 1,000 nodes take a few milliseconds.
- **The page has no build step.** `graph/` holds the app as plain JavaScript and CSS modules, type-checked with TypeScript's `checkJs`, and `axle-cli` embeds them with `include_str!`. The page draws the SVG itself and handles search, focus and zoom. Its logic is in functions tested with Node's test runner.
- **`axle exec` is a run of ad hoc tasks.** Each chosen package gets a task named `<package>#exec` whose command is the one given, waiting for the same tasks in the packages it depends on, and goes through the scheduler with the cache off.
- **The MCP server is JSON-RPC 2.0 over standard input and output,** one message per line, like the daemon. It answers `initialize`, `tools/list`, `tools/call` and `ping`, supports protocol versions 2025-03-26, 2025-06-18 and 2025-11-25, and answers each call by running the `axle` executable it was started from with `--json`, so it reads the repository again for each call and never answers from stale files. Tool results are JSON text, also given as `structuredContent`, with `isError` and Axle's error message when Axle can't answer.

## Code

- **`axle-query`:** `Layout`, and the project graph's JSON.
- **`axle-task-graph`:** `select`, the package selection `axle list` shares with `axle run`, and `exec`, the plan of `axle exec`.
- **`axle-mcp`:** the server, its tools and their schemas.
- **`axle-cli`:** `--filter` and `--tasks` on `axle list`, `axle exec`, `--web`, `--output` and the `html` and `svg` formats of `axle graph`, `axle mcp` and `axle setup agents`.
- **`graph`:** the browser app, and **`inspector`:** the run page, both put together by `axle-cli`'s `page`, which writes the data in so `<` in a name can't end the script.
- **Website:** `axle exec`, `axle mcp` and a guide to using Axle with AI agents; the list and graph pages have their options.

## Tests

- **Selection:** `axle list` with each kind of selector against the fixtures matches `axle run --dry=json` with the same selector.
- **`axle exec`:** order, parallelism, a failing command, `--continue` and labelled output.
- **Layout:** no two nodes overlap, every edge points from a lower layer to a higher one, and 1,000 packages are laid out within the speed budget.
- **Graph app:** search, focus, dependents and dependencies, run with Vitest.
- **Run page:** durations, the timeline's rows, totals, filtering and each task's details, run with Vitest; `axle-cli` checks the page is written with the report inside.
- **HTML and SVG:** the files parse, and contain every node.
- **MCP:** a session that initializes, lists the tools, calls each one against a fixture, and gets an error for an unknown tool or a wrong argument.
- **Setup:** `axle setup agents` writes each file, keeps other servers in existing files, and changes nothing the second time. The guidance keeps what's outside its markers, is rewritten in place, follows `--agent`, shows in `--dry-run`, and refuses a file with only one marker.

## Speed budget

| What                                           | Budget |
| ---------------------------------------------- | ------ |
| Laying out the project graph of 1,000 packages | 50 ms  |

## Decisions

1. **A file, not a local server, for the browser view.** A self-contained HTML file needs no port, can't be reached by other programs, and can be kept or shared. It stays fresh by running the command again.
2. **Layout in Rust.** One layout for SVG and HTML, testable and fast, and the page needs no graph library.
3. **No framework or bundler for the page.** Plain modules embedded in the binary keep the Rust build independent of npm, and the page small.
4. **MCP over standard input and output only.** Agents start the server themselves in the repository, so there's no port, no token and no process to manage. An HTTP transport can follow if an agent needs it.
5. **The configuration files are written into the repository,** so a team shares them through Git; agents that only read a configuration in the user's home folder are left to their own setup.
6. **How `axle exec` plans.** `axle exec` names each package's run `<package>#exec`, and a package waits for the nearest chosen packages it depends on, even through packages that weren't chosen. The command's first word is the program and the rest its arguments, quoted for the shell like a task's `arguments`. A missing command is the error `no-command-given`.
7. **The page highlights, the text formats filter.** With `--affected`, `html` and `svg` keep every chosen node and highlight the affected ones, each task by its own reasons when tasks are compared one by one, since hiding the rest is the page's job; the text formats leave the rest out. The page's script is `graph/src/graph.ts` and `graph/src/app.ts`, with their types stripped, joined into one inline module, with a Content-Security-Policy that allows only inline styles and scripts, and the graph's data is embedded as JSON with `<`, `>` and `&` escaped, so no name can end the script. `--web` opens the page with the system's default handler for files: `open` on macOS, `xdg-open` on Linux and the URL handler on Windows; if that fails, Axle prints where the page is.
8. **A child process for each tool call.** Each tool call runs `axle` as a child process, with standard input closed, rather than calling the engine in the server's process. Every answer then matches what the same command prints in a terminal, the repository is read fresh, and nothing a task prints, or a crash, can corrupt the protocol on standard output. Values that would be read as options, such as a task named `--force`, are refused, and filters are passed as `--filter=<value>`. `run_tasks` first runs `axle run --dry=json` and refuses persistent tasks, which would never finish, and sets `isError` when a task fails, so the agent treats it as a failure. A wrong argument is a tool result with `isError`, an unknown tool a JSON-RPC error, as the protocol asks. Calls are answered one at a time, without progress or cancellation, which keeps the server simple; both can follow if agents need them.
9. **What `axle setup agents` writes.** `axle setup agents` leaves a file that already has an `axle` server alone, so it never undoes a team's own changes to it, and edits the others in place, keeping comments and formatting. When the root `package.json` lists `@axle-rs/axle`, the server runs `node node_modules/@axle-rs/axle/bin/axle.js mcp`. The files are committed and shared between systems, and on Windows `npx`, `pnpm` and the other package managers are scripts that agents can't start without a shell, while `node` is a program everywhere. With Yarn's Plug'n'Play, which has no `node_modules`, it runs `yarn axle mcp`. `axle exec` runs with every environment variable, since it never caches and filtering them would only surprise, and its arguments are quoted for `cmd.exe` so that `"`, `&`, `%` and `!` reach the program as they are.
10. **Which agent reads which guidance.** `AGENTS.md` is the file Cursor and GitHub Copilot read from the root, and Gemini CLI reads it once `context.fileName` names it, so they share one section. Claude Code reads `CLAUDE.md` rather than `AGENTS.md`, and loads an Agent Skill only when its description matches the work, so it gets a skill: the guidance doesn't take up its context until it's needed, and the skill can go into more depth. Axle doesn't edit `CLAUDE.md`, which many teams write by hand.
11. **Guidance between markers.** The guidance is a section of a file people also write in, so Axle owns only the lines between its two markers: it rewrites them on each run, keeping the guidance accurate as Axle and the repository change, and appends the section to a file without them. A file with only one marker stops the command rather than guess where the section ends. The skill uses the same markers after its frontmatter, so a team can add to the file or change its `description` without Axle undoing it.
12. **Guidance names this repository's commands.** It writes the command that starts Axle here, the same one `axle generate ci` uses, such as `pnpm exec axle`, and the usual tasks the repository has, so an agent can copy a command as it is. It stays short and lists only commands that exist, since agents follow what they read literally.
