---
title: 'A distributed build needs a server'
description: 'What "a distributed build needs a server that hands out its tasks, and none is set up" means and how to fix it.'
sidebar:
    order: 145
---

```text
error: a distributed build needs a server that hands out its tasks, and none is set up
hint: Set url under [cache.remote] to the address of a server that runs builds, with axle link <url>. A bucket or a folder can't hand out tasks.
```

## Why it happens

`axle run --distributed` and `axle agent` talk to the server under [`[cache.remote]`](/docs/reference/remote-cache/), and this repository has no `url` there, or its `url` is a bucket, a container or a folder. Those store cache entries and nothing else.

## How to fix it

Connect the repository to a server that [runs builds](/docs/reference/distributed-builds/#what-it-needs) with [`axle link <url>`](/docs/reference/remote-cache/#connecting-a-repository), or set `AXLE_REMOTE_CACHE_URL` in the CI jobs.

Without such a server, [`--shard`](/docs/reference/run/#splitting-a-run-across-ci-jobs) splits a run across CI jobs with any remote cache, or none.
