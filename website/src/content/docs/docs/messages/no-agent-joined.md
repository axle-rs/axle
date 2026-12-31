---
title: 'No agent joined the build'
description: 'What "no agent joined the build within 10 minutes" means and how to fix it.'
sidebar:
    order: 149
---

```text
error: no agent joined the build within 10 minutes
hint: Start axle agent in other CI jobs with the same key, token and [cache.remote] as this one.
```

## Why it happens

`axle run --distributed` runs no task itself: jobs running [`axle agent`](/docs/reference/distributed-builds/#running-agents) do. Ten minutes after the build started, none had asked for a task, so Axle stopped the build instead of waiting for the CI's own time limit.

## How to fix it

- Check that the workflow has jobs that run `axle agent`, and that they aren't waiting for this job with `needs`.
- Agents must use the same `url` and `team` under `[cache.remote]` and [the same key](/docs/reference/distributed-builds/#the-builds-key). Outside the CIs Axle knows, pass `--key` to each.
- An agent that failed says why in its own job's log.
