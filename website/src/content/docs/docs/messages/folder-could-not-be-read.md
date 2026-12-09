---
title: "A folder couldn't be read"
description: 'What "a folder couldn''t be read" means and how to fix it.'
sidebar:
    order: 10
---

```text
warning: Axle couldn't look inside data, so packages in it are missing from the list: Permission denied (os error 13)
hint: Fix the folder's permissions, or narrow the workspace patterns so they don't reach it.
```

The same can happen to a folder the patterns under `projects` in `axle.toml` reach:

```text
warning: Axle couldn't look inside data, so projects in it are missing: Permission denied (os error 13)
hint: Fix the folder's permissions, or narrow the patterns under projects so they don't reach it.
```

## Why it happens

A folder that the workspace patterns, or the `projects` patterns, reach couldn't be opened, often because it belongs to another user, such as a database folder created by Docker. The name of a folder on Linux can also be one that isn't valid Unicode, which Axle can't use. Axle lists every other package and project and names the folder it skipped.

## How to fix it

If the folder holds packages or projects, fix its permissions or rename it. If it doesn't, narrow the patterns so they don't reach it, or add it to `.gitignore`; see [glob patterns](/docs/reference/globs/).
