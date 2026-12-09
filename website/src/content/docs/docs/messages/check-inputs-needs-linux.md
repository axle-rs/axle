---
title: 'Tracing inputs only works on Linux'
description: 'What "tracing the files tasks read only works on Linux" means and how to fix it.'
sidebar:
    order: 58
---

```text
error: tracing the files tasks read only works on Linux, not on Windows
hint: Check inputs with sandbox instead, which works on every system, or trace them on Linux, for example in CI or WSL.
```

## Why it happens

[`--check-inputs`](/docs/reference/run/#checking-inputs) is on, and `--check-inputs-with`, `checkInputsWith` under `[run]` in `axle.toml` or `AXLE_CHECK_INPUTS_WITH` asks for `tracing`. Axle traces the files a task opens through Linux's debugging interface, which macOS and Windows don't offer without administrator rights.

## How to fix it

Leave the setting out, or set it to `sandbox`, the default on macOS and Windows, which runs each task again in a copy of the repository holding only its inputs. To trace, check inputs where tasks run on Linux, such as a CI job or WSL on Windows.
