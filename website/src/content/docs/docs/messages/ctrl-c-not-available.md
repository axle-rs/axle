---
title: "Axle couldn't listen for Ctrl+C"
description: 'What "Axle couldn''t listen for Ctrl+C" means and how to fix it.'
sidebar:
    order: 23
---

```text
error: Axle couldn't listen for Ctrl+C: ...
hint: Run axle again.
```

## Why it happens

The system refused to let Axle notice Ctrl+C, so Axle couldn't stop tasks cleanly and doesn't start them.

## How to fix it

Run Axle again. If it keeps happening, open an [issue](https://github.com/axle-rs/axle/issues/new/choose).
