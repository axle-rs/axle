---
title: 'The history is too short'
description: 'What "the history in this clone doesn''t reach back" means and how to fix it.'
sidebar:
    order: 32
---

```text
warning: the history in this clone doesn't reach back to where it left main, so every package counts as affected
hint: Fetch all of it, for example with fetch-depth: 0 in actions/checkout on GitHub Actions.
```

## Why it happens

Axle compares from the point where your branch left the base branch. This clone is shallow, it holds only the latest commits, and that point isn't among them. Rather than guess, Axle treats every package as affected, so nothing is skipped by mistake.

CI services often clone this way to save time.

## How to fix it

Fetch the whole history. On GitHub Actions:

```yaml
- uses: actions/checkout@v7
  with:
      fetch-depth: 0
```

Elsewhere, run `git fetch --unshallow`.
