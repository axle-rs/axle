---
title: "A distributed build couldn't start"
description: 'What "Axle couldn''t start the build" means and how to fix it.'
sidebar:
    order: 147
---

```text
error: Axle couldn't start the build: one with this key already exists
hint: A key names one build. Run the CI job again as a new attempt, or give another --build-key.
```

## Why it happens

`axle run --distributed` sends the list of tasks to the server before any agent can run one, and the server didn't take it. The text after the colon says why:

- **one with this key already exists**: a build was already started with [this key](/docs/reference/distributed-builds/#the-builds-key), such as by running the same command twice in one CI run.
- **the server refused the token**: the token is unknown, may not use the team, or may only read.
- **the server doesn't run builds**: the `url` is a server that only stores cache entries, as `axle-server` is.
- anything else is the server's own answer, or the network.

## How to fix it

- Start one build per CI run, or give each its own `--build-key`.
- Log in again with `axle login`, or set `AXLE_REMOTE_CACHE_TOKEN` to a token that may write.
- Check `url` under `[cache.remote]`. A server that doesn't run builds can still share a run with [`--shard`](/docs/reference/run/#splitting-a-run-across-ci-jobs).
