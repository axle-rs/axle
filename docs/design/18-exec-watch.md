# Design: running a command again on changes

[Watch mode](09-watch-mode.md) runs scripts again when their inputs change. Some work isn't a script: a type check, a linter run by hand, a sync to a dev machine. `axle exec --watch` runs any command again in the packages a change reaches.

## What the user sees

```sh
axle exec --watch --filter "./packages/*" -- npx tsc --noEmit
```

```text
Running npx tsc --noEmit in 3 packages with pnpm, up to 16 tasks at once.

@acme/core#exec  Found 0 errors.
@acme/ui#exec    Found 0 errors.
@acme/web#exec   Found 0 errors.

3 tasks passed in 3.4s

Waiting for changes. Press Ctrl+C to stop.

Changed packages/ui/src/button.tsx
@acme/ui#exec    Found 0 errors.
@acme/web#exec   Found 0 errors.

2 tasks passed in 2.2s
```

- The first run is `axle exec`'s: the command in each chosen package, dependencies first.
- After a change, the command runs again in the chosen packages the change reaches: the package that owns a changed file, and every package that depends on it, directly or through others. A changed file outside every package reaches every package, unless `globalInputs` in `axle.toml` says which root files count.
- After a change the command gets `AXLE_CHANGED_PACKAGES`, the changed packages among this one and those it depends on, and `AXLE_CHANGED_FILES`, the changed files in them and changed files outside every package. Both hold one entry per line; files are relative to the root, with `/`. Neither is set on the first run.
- Everything else is `axle watch`'s: the files that count, `[watch]` `ignore`, a change during a run stopping it and starting the next with everything changed, mistakes in `axle.toml` shown until fixed, `--json` with a `run` number and `watch-change`, `--log-file`, and Ctrl+C ending it with 0.
- `--watch` can't be combined with `--affected` or `--ui`.

No setting in `axle.toml` is needed.

## How it works

- `main` sends `axle exec --watch` to the same session as `axle watch`, with the command in `RunOptions::exec`, so planning goes through `axle_task_graph::exec` as without `--watch`.
- Each change reads the repository again and plans again, as `axle watch` does. Where `axle watch` asks `watching::Selection` which tasks' hashes changed, `exec` asks `watching::affected`: it turns the changed files into `axle_task_graph::Changed`, calls `axle_task_graph::affected`, the same function `axle affected` uses, keeps the tasks of affected packages, and sets the two variables in each kept task's `setEnv`. `watching::narrow` cuts the plan down to them, as for scripts.

## Decisions

- **Reuse the watch session rather than add a loop to `axle exec`.** Watching files, collecting bursts, stopping a run for a newer change, reading the repository again and the JSON events already exist and are tested in `axle watch`. A second loop would drift from it.
- **Affected means the changed package and its dependents, as `axle affected` decides.** `exec` tasks aren't cached and have no inputs, so hashes can't tell what changed. The package graph can, and using `axle_task_graph::affected` gives the same answer as `axle affected` and `--affected`, root files and `globalInputs` included.
- **Packages and files in variables, one per line.** A line break can't appear in a package name and rarely in a path, while a space can; shells split on line breaks as on spaces, so `$AXLE_CHANGED_FILES` unquoted still gives one argument per file, and a script can split on `\n` and keep paths with spaces whole.
- **Files relative to the root.** A dependent package runs because of files in another package, which a path relative to its own folder would reach only through `..`. `AXLE_ROOT`, already set for every task, turns them into full paths.
- **Variables only after a change.** Their absence tells the command it's the first run and should do everything.
- **No `--affected` or `--ui`.** `--affected` chooses packages once against a Git base, which a session that follows the working tree doesn't need, and watch mode only prints labelled lines.
