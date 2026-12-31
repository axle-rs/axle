---
title: 'An agent found no build'
description: 'What "no build with the key started within" means and how to fix it.'
sidebar:
    order: 150
---

```text
error: no build with the key github-9213-1 started within 10m 0s
hint: Check that axle run --distributed runs in the same CI run, with the same key and [cache.remote]. A longer --wait gives it more time.
```

## Why it happens

[`axle agent`](/docs/reference/distributed-builds/#running-agents) waits for a build with its key to start, so that jobs can start in any order. None did within `--wait`, which is 10 minutes by default.

## How to fix it

- Check that a job in the same CI run runs `axle run --distributed`, and that it got as far as starting the build: its log says why if it didn't.
- Both must use the same `url` and `team` under `[cache.remote]`, and [the same key](/docs/reference/distributed-builds/#the-builds-key).
- If the starting job needs longer, such as for a slow install, give the agents `--wait 1800`.
