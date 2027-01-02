---
title: Distributed builds
description: Spread one run over several CI jobs that pull tasks from a server one at a time, with axle run --distributed and axle agent.
---

```sh
axle run <task>... --distributed [--build-key <key>] [--split <count>] [options]
axle agent [--key <key>] [--name <name>] [--parallel <count>] [--wait <seconds>] [--only <task>]...
```

A distributed build spreads one run over several CI jobs. One job starts the build with `axle run --distributed`: it works out the tasks, sends the list to a server, and prints each task's output as it comes in. The other jobs run `axle agent`: each asks the server for a task that's ready, runs it, and asks again until none are left.

Unlike [`--shard`](/docs/reference/run/#splitting-a-run-across-ci-jobs), nothing is divided up front. A task goes to whichever agent is free, tasks that others wait for run once, and the job that started the build shows the whole run and exits with its result.

[Axle Cloud](/docs/cloud/builds/) is a hosted server for distributed builds, with a page for each build and its logs.

## What it needs

- A server that hands out tasks, set as `url` under [`[cache.remote]`](/docs/reference/remote-cache/). `axle-server` stores cache entries only, so this is for a server built for it. A bucket or a folder can't do it.
- A token that may write, for the starting job and every agent.
- The same commit checked out and installed in every job.
- The remote cache left on for reading and writing. An agent gets the results of the tasks its task waits for from the cache, and puts its own there for the next agent.

## Starting a build

```sh
axle run build test --affected --distributed
```

Every option that chooses tasks works as usual: `--filter`, `--affected`, `--variant`. The job runs none of the tasks itself. It prints their output and the run's summary as agents finish them, writes [`--summarize`](/docs/reference/run/#caching) and sends the [run report](/docs/reference/remote-cache/#run-reports) as any run does, and exits with `0`, or with the first failed task's exit code.

`--continue` decides what a failure stops, as in any run: without it the tasks that haven't started are left out, and with it only the tasks that wait for the failed one are.

Ctrl+C, or a cancelled CI job, stops the build: tasks that are running finish, and agents get no more.

A task that keeps running, such as a dev server, or that needs the terminal can't go to an agent, so a run that includes one [is refused](/docs/messages/task-cannot-be-distributed/). `--distributed` can't be combined with `--shard`.

## Sharing a test task between agents

```sh
axle run test --distributed --split 4
```

One slow test task would otherwise keep a single agent busy while the others wait. `--split <count>` cuts each requested task that sets [`split = true`](/docs/reference/run/#splitting-a-run-across-ci-jobs) into that many pieces, from 2 to 256, and any free agent takes a piece. Each piece gets its share of the test files for `{testFiles}`, dealt out by size as `--shard` does, and tasks that wait for the task start once every piece has passed.

The starting job still shows one task: the output of its pieces together, passed only when all of them did. A piece left with no test files passes without running anything.

## Running agents

```sh
axle agent
```

An agent waits for the build to start, for 10 minutes unless `--wait` gives another number of seconds, so the jobs can start in any order. It then runs tasks until the build ends and exits with `0`, whatever the tasks' results were: the starting job reports those.

| Option               | What it does                                                         |
| -------------------- | -------------------------------------------------------------------- |
| `--key <key>`        | the build to join; see [the build's key](#the-builds-key)            |
| `--name <name>`      | the name its tasks are listed under, by default the CI runner's name |
| `--parallel <count>` | how many tasks it runs at once, `1` by default                       |
| `--wait <seconds>`   | how long it waits for the build to start, `600` by default           |
| `--only <task>`      | take only tasks with this name, such as `build`; repeat it for more  |

Each task runs as `axle run <package>#<task>` in the agent's checkout, with `--shard` for a piece of a split task, so its inputs, environment and caching are what they'd be in any run. An agent that stops answering, such as a CI job that was cancelled, loses its task after 90 seconds, and another agent runs it.

## The build's key

The starting job and its agents find each other by a key. On GitHub Actions, GitLab CI, Bitbucket Pipelines, Azure Pipelines, Buildkite and CircleCI, Axle uses the id of the CI run, so jobs of one workflow run join the same build without any setup. A re-run gets a new key on GitHub Actions, where the attempt's number is part of it.

Elsewhere, give every job the same `--build-key` and `--key`, or set `AXLE_BUILD_KEY`. A key names one build: starting a second build with a key that was used [is refused](/docs/messages/build-not-started/).

## In GitHub Actions

```yaml
jobs:
    build:
        runs-on: ubuntu-latest
        steps:
            - uses: actions/checkout@v7
            - run: pnpm install --frozen-lockfile
            - run: pnpm axle run build test --affected --distributed
    agents:
        runs-on: ubuntu-latest
        strategy:
            matrix:
                agent: [1, 2, 3, 4]
        steps:
            - uses: actions/checkout@v7
            - run: pnpm install --frozen-lockfile
            - run: pnpm axle agent
```

Both jobs need the token, as `AXLE_REMOTE_CACHE_TOKEN` or through [the CI's identity token](/docs/reference/remote-cache/#ci-without-a-stored-token).

## The protocol

Any server that answers these requests can run builds. They sit beside the [remote cache's HTTP API](/docs/reference/remote-cache/#the-http-api), with the same `Authorization: Bearer <token>` and `team`, and errors as `{ "error": "…" }`. Every request needs a token that may write. This is version `1`, which requests carry as `protocol`.

| Request                                  | Sent by | Answer                                                                                   |
| ---------------------------------------- | ------- | ---------------------------------------------------------------------------------------- |
| `POST /v1/builds?team=<team>`            | starter | `201` with `{ "id", "url" }`, `409` when the key was used, `400` for a list it can't run |
| `GET /v1/builds/<id>/finished?after=<n>` | starter | `200` with the tasks finished since `n`                                                  |
| `POST /v1/builds/<id>/stop`              | starter | `204`                                                                                    |
| `POST /v1/builds/claim?team=<team>`      | agent   | `200` with what to do next, `404` with an error while no build has the key               |
| `POST /v1/builds/<id>/beat`              | agent   | `204`, or `409` when the task is no longer this agent's                                  |
| `POST /v1/builds/<id>/finished`          | agent   | `204`, or `409` when the task is no longer this agent's                                  |

A `404` with no error means the server doesn't run builds.

### Starting

The body of `POST /v1/builds` holds the fields of a [run report](/docs/reference/remote-cache/#run-reports) that describe the repository, `repository` to `ci`, and:

| Field       | Meaning                                                                                                                |
| ----------- | ---------------------------------------------------------------------------------------------------------------------- |
| `protocol`  | `1`                                                                                                                    |
| `key`       | the build's key                                                                                                        |
| `command`   | the command that started it, such as `axle run build test`                                                             |
| `ciUrl`     | the page of the CI run that started it, from the CI's variables, where the run can be started again; `null` outside CI |
| `keepGoing` | `true` when a failure only stops the tasks that wait for the failed one                                                |
| `tasks`     | every task as `{ "task": "<package>#<task>", "waitsFor": [...] }`, where `waitsFor` names others in the list           |

A piece of a split task is a task of its own in the list. It has a `shard`, its number and the count as in `2/4`, and its `task` is the task's ID, a space and that `shard`: `{ "task": "web#test 2/4", "shard": "2/4", "waitsFor": [...] }`. A server only has to keep `shard` and hand it back with the task.

The `url` in the answer is a page that shows the build, which Axle prints.

### Claiming

An agent sends `{ "protocol": 1, "key", "agent" }`, where `agent` is its name, and gets one of:

| Answer                                | Meaning                                            |
| ------------------------------------- | -------------------------------------------------- |
| `{ "build", "task" }`                 | run this task; with `"shard"` too, run that piece  |
| `{ "build", "wait": true }`           | nothing is ready; ask again in a second            |
| `{ "build", "done": true, "status" }` | the build ended as `passed`, `failed` or `stopped` |

A task is ready once every task it waits for has passed. While it runs a task, the agent sends `{ "agent", "task", "events" }` to `beat`: every 2 seconds while the task prints, with the `output` events since the last beat, and at least every 30 seconds with none. A server can show that output before the task ends, and gives the task to another agent when it hears nothing for 90 seconds.

### Finishing

An agent ends a task with `{ "agent", "task", "status", "events" }`. `status` is `passed`, `cached` or `failed`, and `events` are the task's own lines of [`axle run --json`](/docs/reference/run/#json-events): `task-started`, `cache-hit`, `output` and `task-finished`. The agent adds `atMs` to each `output` event, the milliseconds since it started the task. An agent sends at most 1 MB of a task's output.

When a task fails, the server marks the tasks that can no longer run as `skipped`: the ones that wait for it with `keepGoing`, every task that hasn't started without. The build ends once no task is waiting or running.

### Following

The starter asks for `finished?after=<n>` about once a second, with `0` first and then the highest `order` it has seen:

```json
{
    "status": "running",
    "agents": 4,
    "tasks": [
        {
            "order": 12,
            "task": "@acme/ui#build",
            "status": "passed",
            "agent": "runner-3",
            "startedMs": 5210,
            "finishedMs": 9480,
            "events": []
        }
    ]
}
```

`status` is `running`, `passed`, `failed` or `stopped`, and `agents` is how many have joined. A task's `status` is what the agent sent, or `skipped`. `startedMs` and `finishedMs` count from the build's start. Axle gives up on a build that [no agent joins](/docs/messages/no-agent-joined/) within 10 minutes.
