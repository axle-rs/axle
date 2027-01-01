---
title: Builds
description: Start, watch, stop and rerun distributed builds in the Axle Cloud dashboard.
---

A build is one [distributed build](/docs/reference/distributed-builds/): a run that one CI job starts with `axle run --distributed` and other jobs carry out with `axle agent`. Axle Cloud hands the tasks to the agents one at a time and collects what they print.

```sh
axle run build test --distributed
axle agent
```

## Start a build

Builds start from CI, not from the dashboard. Start a build on the Builds page shows the two commands and a workflow to copy:

```yaml
env:
    AXLE_REMOTE_CACHE_TOKEN: ${{ secrets.AXLE_REMOTE_CACHE_TOKEN }}
jobs:
    build:
        runs-on: ubuntu-latest
        steps:
            - uses: actions/checkout@v7
            - run: pnpm install --frozen-lockfile
            - run: pnpm axle run build test --distributed
    agent:
        runs-on: ubuntu-latest
        strategy:
            matrix:
                agent: [1, 2, 3]
        steps:
            - uses: actions/checkout@v7
            - run: pnpm install --frozen-lockfile
            - run: pnpm axle agent
```

Jobs of one CI run find each other by the run's id, and both need a token that may write. Anywhere else, give both commands the same name with `--build-key` and `--key`.

## Watch a build

A build's page shows its tasks, the agents working on it and each task's log while it runs. It links to the run report the starting job sent and to the CI run that started it.

An owner or admin can stop a running build, which the Activity page records. Run again opens the CI run that started the build, where it is started again.

## What the service does for you

- A task goes out once the tasks it waits for have passed.
- An agent that sends no sign of life for 90 seconds loses its task to another agent.
- A build still running after a day is stopped.
- With `--split <count>`, a task marked `split = true` is handed out as that many pieces, and the build's page shows it once with a switch between its pieces' logs.

## Agent minutes

The time agents spend running tasks is counted in minutes, from when an agent takes a task to when it reports back. See [Billing and usage](/docs/cloud/billing/).
