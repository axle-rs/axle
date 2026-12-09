---
title: 'axle.toml already exists'
description: 'What "axle.toml already exists" means and how to fix it.'
sidebar:
    order: 55
---

```text
error: axle.toml already exists
hint: Run axle init --force to replace it, or edit it by hand.
```

## Why it happens

[`axle init`](/docs/reference/init/) writes a new `axle.toml`, and it never overwrites one that is there, so settings someone wrote aren't lost by accident.

## How to fix it

Edit the file by hand to add what you need, or run `axle init --force` to replace it. Run `axle init --dry-run` first to see what would change.
