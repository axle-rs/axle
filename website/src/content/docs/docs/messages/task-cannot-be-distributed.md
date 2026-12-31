---
title: "A task can't run on an agent"
description: 'What "keeps running or needs the terminal, so an agent can''t run it" means and how to fix it.'
sidebar:
    order: 146
---

```text
error: web#dev keeps running or needs the terminal, so an agent can't run it
hint: Run it without --distributed, or leave it out of this build.
```

## Why it happens

A [distributed build](/docs/reference/distributed-builds/) ends when its last task does, and an agent runs each task with no terminal. The run includes a task that never ends, such as a dev server, or one that is `interactive`.

## How to fix it

Run that task in a job of its own without `--distributed`, or name only the tasks that finish, such as `axle run build test --distributed`.
