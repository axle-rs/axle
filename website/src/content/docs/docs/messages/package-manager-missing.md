---
title: "The package manager isn't installed"
description: 'What "the package manager isn''t installed" means and how to fix it.'
sidebar:
    order: 18
---

```text
error: this repository uses pnpm, which isn't installed
hint: Install pnpm from https://pnpm.io/installation, then run axle again.
```

## Why it happens

Axle runs scripts with the package manager the repository uses, and couldn't find it on your `PATH`.

## How to fix it

Install it, or correct the `packageManager` field or lockfile if the repository uses another one; see [the package manager](/docs/crafting-your-repository/structuring-a-repository/#the-package-manager).
