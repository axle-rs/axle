---
title: "An agent couldn't run a task"
description: 'What "the agent couldn''t start axle run" means and how to fix it.'
sidebar:
    order: 151
---

```text
error: the agent couldn't start axle run for @acme/ui#build: program not found
hint: Check that axle is installed where the agent runs.
```

## Why it happens

[`axle agent`](/docs/reference/distributed-builds/#running-agents) runs each task it is given as `axle run <package>#<task>`, with the same `axle` program it was started from. The system couldn't start that program, for the reason after the colon.

## How to fix it

Install Axle in the job the way the repository does, such as with `pnpm install`, and start the agent through the package manager, such as `pnpm axle agent`. The task goes to another agent 90 seconds after this one stops.
