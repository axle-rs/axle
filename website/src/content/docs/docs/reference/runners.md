---
title: Runners
description: Turn a machine into one that builds what a server queues, with axle runner, and the protocol the two speak.
---

```sh
axle runner [--url <url>] [--team <team>] [--name <name>] [--dir <folder>] [--job <id>] [--once]
```

A runner is a machine that builds for a server. The server queues a job when code is pushed. `axle runner` asks for one, checks the code out, reads what to run from the [`[ci]` section](/docs/reference/configuration/#ci) of the repository's `axle.toml`, runs it, and sends back what was printed. It then asks for the next job.

A build that needs several machines is several jobs. The machine that takes the first job starts a [distributed build](/docs/reference/distributed-builds/), and all of them run its tasks as agents.

## What it needs

- A server that queues jobs, such as [Axle Cloud](/docs/cloud/ci/). The open-source `axle-server` stores cache entries only.
- The server's address, from `--url` or `AXLE_REMOTE_CACHE_URL`, and a token that may write in `AXLE_REMOTE_CACHE_TOKEN`.
- Git, and whatever the repository's setup command and tasks need, such as Node.js and a package manager.

## Starting a runner

```sh
AXLE_REMOTE_CACHE_TOKEN=<token> axle runner --url https://cloud.example.com/o/acme
```

The runner keeps going until it's stopped, one job at a time. Start several on one machine, each with its own `--name`, to run several jobs at once.

| Option   | What it does                                                                     |
| -------- | -------------------------------------------------------------------------------- |
| `--url`  | The server's address. Defaults to `AXLE_REMOTE_CACHE_URL`.                       |
| `--team` | The team on the server whose jobs to take. Defaults to `AXLE_REMOTE_CACHE_TEAM`. |
| `--name` | The name the machine is listed under. Defaults to its host name.                 |
| `--dir`  | Where jobs are checked out. Defaults to the system's temporary folder.           |
| `--once` | Stop after one job, for a machine that's thrown away after each build.           |
| `--job`  | Run this one job, then stop. A server uses it for machines it starts itself.     |

## What a job does

1. It clones the repository into a new folder under `--dir` and checks out the job's commit, or the tip of its branch when the job names no commit.
2. It reads `[ci]` from the root `axle.toml`. On the build's first job it sends that to the server as the build's plan, and stops there when the server answers that this branch isn't built.
3. It runs the `prepare` commands in that folder at the same time, then `setup`, all through the shell. On the build's first job it then sends the server what [`axle boundaries`](/docs/reference/boundaries/) found and the project graph.
4. It runs `axle agent`. On the build's first job it also runs `axle run <tasks> --distributed`, which hands the tasks to every machine's agent, and then each `after` command in order.
5. It deletes the folder.

The Axle commands get the build's key in `AXLE_BUILD_KEY` and the server's address and team, and every command gets `CI=true`, the runner's own token and the repository's name as the server knows it in `AXLE_REPOSITORY`. A job passes when every step exits with `0`. Each job runs as the user who started the runner, so only run code you trust on a machine that holds anything else.

## The protocol

Any server that answers these requests can hand jobs to runners. They sit beside the [remote cache's HTTP API](/docs/reference/remote-cache/#the-http-api) and the [build protocol](/docs/reference/distributed-builds/#the-protocol), with the same `Authorization: Bearer <token>` and `team`, and errors as `{ "error": "…" }`. Every request needs a token that may write. This is version `1`, which a claim carries as `protocol`.

| Request                       | Answer                                                   |
| ----------------------------- | -------------------------------------------------------- |
| `POST /v1/runners/claim`      | `200` with a job, or with `{ "wait": true }`             |
| `POST /v1/jobs/<id>/plan`     | `200` with `{ "run" }`, or `409` when the job was taken  |
| `POST /v1/jobs/<id>/survey`   | `204`, or `200` with `"fail": true` to fail the job      |
| `POST /v1/jobs/<id>/beat`     | `200` with `{ "stop" }`, or `409` when the job was taken |
| `POST /v1/jobs/<id>/finished` | `204`, or `409` when the job was taken                   |

A `404` with no error means the server doesn't hand out jobs.

### Claiming

```json
{ "protocol": 1, "runner": "box-1", "version": "1.1.0", "system": "linux x86_64", "job": null }
```

`job` is `null` for any waiting job, or the id of the one job a runner was started for. The answer is `{ "wait": true }` when there's nothing to do, and the runner asks again five seconds later. Otherwise it's the job:

```json
{
    "job": 41,
    "build": 7,
    "key": "ci-0a1b2c3d4e5f6071",
    "url": "https://cloud.example.com/acme/builds/7",
    "repository": "acme/shop",
    "clone": { "url": "https://github.com/acme/shop", "token": null },
    "commit": "9f2c1e7",
    "branch": "main",
    "pullRequest": null,
    "first": true,
    "cacheToken": null,
    "only": []
}
```

`clone.token`, when set, signs the clone in as `x-access-token`. Without it the runner clones with the machine's own Git credentials. `first` is `true` on the build's first job, whose machine sends the plan and starts the build, and `false` on the others. A new build has one job; the plan tells the server how many more to queue. `cacheToken`, when set, is a token for this job alone: the runner gives it to the job's commands and tasks in place of its own, which lets a server keep what a pull request stores in the cache apart from the rest. `only` names the tasks this job's machine takes, as [`axle agent --only`](/docs/reference/distributed-builds/#running-agents) does, and is empty for a machine that takes any.

### Planning

The first job's runner sends what `[ci]` says before it runs anything from it:

```json
{
    "runner": "box-1",
    "setup": "pnpm install --frozen-lockfile",
    "prepare": ["corepack enable"],
    "size": "large",
    "image": "node-24",
    "tasks": "build test",
    "after": ["./scripts/publish-preview.sh"],
    "machines": 3,
    "pools": [
        { "name": "heavy", "machines": 2, "size": "xlarge", "image": null, "tasks": ["build"] }
    ],
    "branches": ["main", "release/*"],
    "pullRequests": true
}
```

The answer is `{ "run": true }`, after which the server queues a job for each further machine and for each machine of each pool, or `{ "run": false, "reason": "…" }` when the build shouldn't go on, such as a push to a branch that `branches` leaves out. The runner then prints the reason and finishes the job as `stopped`. A `400` means the server won't take the plan, and the job fails.

### Surveying

After `setup`, the build's first job sends what it learned about the repository:

```json
{
    "runner": "box-1",
    "boundaries": {
        "formatVersion": 1,
        "projects": 3,
        "dependencies": 4,
        "imports": 12,
        "problems": []
    },
    "graph": { "formatVersion": 1, "projects": [], "tasks": [] }
}
```

`boundaries` is what [`axle boundaries --json`](/docs/reference/boundaries/#options) prints and `graph` is what [`axle graph --format json`](/docs/reference/graph/#formats) prints; either is `null` when the command printed nothing to read. A server that doesn't keep these can answer anything, and the job goes on.

A server that enforces rules of its own can fail the job here, by answering `200` with what the build breaks:

```json
{
    "fail": true,
    "count": 1,
    "problems": ["web uses react, which the rule \"No React\" doesn't allow"]
}
```

The runner prints each of `problems` and [an error](/docs/messages/rules-broken/), and the job fails before its tasks run. Problems that `axle boundaries` itself found don't fail the job; add `axle boundaries` to `after` for that.

### Beating

While a job runs, the runner sends what was printed since its last beat, every two seconds while there's output and every thirty otherwise:

```json
{
    "runner": "box-1",
    "lines": [{ "stream": "stdout", "line": "$ pnpm install", "atMs": 1400 }],
    "usage": [
        { "atMs": 5000, "cpu": 62.5, "memory": 3221225472, "memoryTotal": 8589934592, "cores": 4 }
    ]
}
```

`atMs` counts from the job's start. `usage` holds what the machine measured since the last beat, one sample every five seconds: `cpu` is the share of all its cores in use, from 0 to 100, and `memory` and `memoryTotal` are bytes. A server may ignore it. A server gives a job that sends no beat for 90 seconds up as failed. An answer of `{ "stop": true }`, or a `409`, tells the runner to end the job's commands.

### Finishing

```json
{ "runner": "box-1", "status": "passed", "lines": [], "usage": [] }
```

`status` is `passed`, `failed` or `stopped`, and `lines` and `usage` hold what was printed and measured since the last beat.
