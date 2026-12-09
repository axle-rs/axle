---
title: Files are out of date
description: 'What "these files are out of date" means and how to fix it.'
sidebar:
    order: 96
---

```text
error: these files are out of date: packages/web/tsconfig.json
hint: Run axle sync, then commit the files it changes.
```

## Why it happens

[`axle sync --check`](/docs/reference/sync/) found files that don't match the graph, such as a `tsconfig.json` whose `references` miss a package it now depends on. It usually means a dependency was added or removed in a `package.json` without running `axle sync`.

## How to fix it

Run `axle sync`, check the changes, and commit them. `axle sync --dry-run` shows them first.
