---
title: "A workspace pattern isn't valid"
description: 'What "a workspace pattern isn''t valid" means and how to fix it.'
sidebar:
    order: 5
---

```text
error: the pattern "packages/[a" in pnpm-workspace.yaml isn't a valid pattern: unclosed character class; missing ']'
hint: Fix the pattern, then run axle again. Use * for one folder level and ** for any number.
```

## Why it happens

A pattern in `pnpm-workspace.yaml` or in the `workspaces` field of `package.json` can't be read as a glob, for example because a `[` or `{` is never closed.

## How to fix it

Fix the pattern. The [glob patterns](/docs/reference/globs/) page shows what each symbol means.
