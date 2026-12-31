---
title: 'Axle lost a distributed build'
description: 'What "Axle lost the server that runs the build" means and how to fix it.'
sidebar:
    order: 148
---

```text
error: Axle lost the server that runs the build: the server didn't answer within 30s
hint: Check the network and the server, then start the build again.
```

## Why it happens

The job that started a [distributed build](/docs/reference/distributed-builds/), or one of its agents, asked the server five times in a row and got no answer it could use: the server couldn't be reached, answered with an error, or no longer knows the build. One failed request is not enough, so a short network problem doesn't end a build.

For an agent the message may say that the server gave it no task or didn't take a task's result, with the server's reason.

## How to fix it

Check that the server is up and can be reached from CI, then run the workflow again. Tasks that finished before the build was lost are in the remote cache, so the next build restores them instead of running them.
