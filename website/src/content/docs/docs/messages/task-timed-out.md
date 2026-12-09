---
title: 'A task ran longer than its timeout'
description: 'What "ran longer than its timeout, so Axle stopped it" means and how to fix it.'
sidebar:
    order: 121
---

```text
web#e2e  Axle stopped this task: it ran longer than its timeout of 15m
warning: web#e2e: ran longer than its timeout of 15m, so Axle stopped it
hint: Find out why it hangs or got slower, or give it more time with a longer timeout in axle.toml.
error: web#e2e failed with exit code 1
```

## Why it happens

The task has a [`timeout`](/docs/reference/configuration/#retries-and-timeouts) in `axle.toml`, and it was still running when that time ran out. Axle stopped it, killed it if it hadn't ended 5 seconds later, and failed it, so the tasks waiting for it don't run. With `retries`, Axle runs it again first.

A task usually runs this long because it's waiting for something that never comes: a test that waits for a server that didn't start, a prompt for input, a lock another process holds, or a watch mode that a tool started on its own because it didn't see `CI`.

## How to fix it

Run the task by itself and watch where it stops making progress:

```sh
axle run web#e2e --only
```

If it really needs longer, such as on a slower CI machine, raise the limit:

```toml
[tasks.e2e]
timeout = "30m"
```
