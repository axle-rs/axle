# axle-task-graph

Builds the task graph from the packages, their dependencies and the `dependsOn` and `with` of each task in `axle.toml`.

- **Planning:** it selects packages with filters, including by tag, works out which packages and tasks a change affects, and matches files against each task's `inputs`. `select` chooses packages with filters and `--affected`, for `axle run` and `axle list` alike, and `exec` plans `axle exec`, one `<package>#exec` task for each chosen package.
- **Checks:** it refuses tasks that wait for each other, dependencies that name no task, tasks that wait for a persistent task with no ready check, and `^outputs` from a task that declares no outputs.
- **Explaining:** `why` explains which change affects a task, through the tasks it waits for.
- **Test impact:** given an `Impact`, the plan chooses, for each task whose `arguments` hold `{changedFiles}` or `{testFiles}`, the changed files it reads and its test files that reach them. It expands the placeholders into paths from the task's folder, or falls back to `fallbackArguments` and says why in `Task::selection`. `plan_tests` does it for every task, for `axle affected --files`. See [docs/design/20-test-impact.md](../../docs/design/20-test-impact.md).
- **Watch mode:** `Plan::keep` cuts a plan down to some of its tasks and the order between them, for each run of `axle watch`.
- **Shards:** given a `Shard`, for `axle run --shard`, the plan keeps one CI job's share of the requested tasks, dealt out in order of their IDs so every job agrees, with the tasks they wait for. A task with `split = true` stays in every job with its share of the test files instead, dealt out by size, and leaves a job with no files out.
