## Axle

This repository builds with Axle, the build tool for monorepos. Run it as `{axle}`. Its tasks are the scripts in each `package.json`, and the commands in `axle.toml` files.

### Running tasks

- Run scripts through Axle, such as `{axle} run {tasks}`, rather than with the package manager or in each package's folder. Axle first runs the tasks of the packages each one depends on, runs the rest in parallel, and takes unchanged results from the cache, replaying their output.
- `{axle} run web#build` runs one package's task, and `--filter` chooses packages: `--filter web` for one, `--filter "web..."` for it and what it depends on, `--filter "...ui"` for it and what depends on it.
- `--only` leaves out the tasks the named ones depend on. Don't add `--force`, which ignores the cache, unless asked to.
- `--dry` shows what would run, and whether each task would come from the cache, without running anything.
- `--output-logs errors-only` prints only the output of tasks that fail. The run exits with an error when a task fails, and prints that task's output.
- Persistent tasks, such as `dev` or `start`, run until stopped. Don't start them to check your work; run the build and tests instead.

### Before committing

Run `{axle} run {tasks} --affected`. It runs the tasks only in the packages your change affects, and in those that depend on them, so it's quicker than running everything and still catches what the change breaks.

### Seeing what a change affects

- `{axle} affected` lists the packages the working tree's changes affect, compared with the default branch, and why: the files that changed in each, or the dependency that was affected. `--base <ref>` compares with another branch or commit.
- `{axle} why affected <package>` explains why one package is affected, or why it isn't.
- `{axle} graph {tasks} --affected` shows the tasks such a run would include, and what each waits for.

### When a task missed the cache

`{axle} why miss <package>#<task>` says what changed since the task's last cached run: a file, an environment variable, a locked dependency version, an argument, or something in a task it depends on. A task that reads a file or variable its settings don't list can come from the cache wrongly; add it to the task's `inputs` or `env` in `axle.toml`.

### Finding your way around

- `{axle} list` shows every package with its folder, scripts and the packages it depends on. `{axle} list --tasks` lists every task with its command and description.
- `{axle} show <package>` prints each of the package's tasks with its final settings, and the file and line each one came from.
- Add `--json` to `list`, `show` and `affected` for output that's easier to read in a program.

### Configuration

- The root `axle.toml` holds settings for the whole repository; `[tasks.<script>]` there applies to that script in every package. A package's own `axle.toml`, beside its `package.json`, changes its tasks only, and wins.
- The usual task keys are `dependsOn` (`^build` waits for `build` in the packages this one depends on), `inputs` and `outputs` (file patterns relative to the package), `env` (variables that change the task's hash), `cache` and `persistent`.
- A list containing `"..."` adds to the weaker setting instead of replacing it, such as `outputs = ["...", ".next/**"]`.
- Run `{axle} show <package>` after a change to check the result. Axle stops with an error that names the file, line and column of a mistake in `axle.toml`.

### Axle's MCP server

`{axle} mcp` is an MCP server with the same answers as tools: `list_projects`, `show_project`, `list_tasks`, `affected`, `explain_miss` and `run_tasks`. When it's connected, prefer its tools to parsing command output.
