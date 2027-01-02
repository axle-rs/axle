---
title: Nothing was printed for too long
description: 'What "nothing was printed for 10m, so the command was stopped" means in a build''s log and how to fix it.'
sidebar:
    order: 156
---

```text
error: nothing was printed for 10m, so the command was stopped
hint: Find why it hangs, or raise silence under [ci] in axle.toml.
```

## Why it happens

`silence` under [`[ci]`](/docs/reference/configuration/#ci) says how long a build may go without printing a line. [`axle runner`](/docs/reference/runners/) watches every `prepare`, `setup` and `after` command and the run of the tasks. When none of them, and no task, printed anything for that long, the runner stopped the command it was waiting on and failed the job, so a hung command doesn't hold a machine for hours.

## How to fix it

The last lines of the log before the error show where it stopped. A command waiting for input, a test that never ends and a download that stalled are the usual causes.

If the step is only slow and quiet, raise the limit, or have the command print progress:

```toml
[ci]
silence = "30m"
```

Without `silence` there is no limit.
