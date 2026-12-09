---
title: 'An after hook failed'
description: 'What "the after hook failed" means and how to fix it.'
sidebar:
    order: 51
---

```text
warning: the after hook "node scripts/upload-report.mjs" failed with exit code 1
hint: Run the command by itself to see what went wrong, or fix it under [hooks] in axle.toml.
```

## Why it happens

A command under `after` in `[hooks]` ended with an exit code other than 0, or couldn't start. The tasks have already run by then, so this is a warning and doesn't change the exit code of the run.

## How to fix it

Run the command by itself at the repository root, with `AXLE_RUN_STATUS` set as Axle would set it, to see what went wrong.
