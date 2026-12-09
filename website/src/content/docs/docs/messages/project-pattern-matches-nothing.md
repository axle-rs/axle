---
title: 'A projects pattern matches nothing'
description: 'What "a pattern under projects in axle.toml matches no folder" means and how to fix it.'
sidebar:
    order: 54
---

```text
warning: the pattern "tools/*" under projects in axle.toml doesn't match any folder with an axle.toml, so it adds no projects
hint: Fix or remove the pattern, or add an axle.toml with a name to the folder.
```

## Why it happens

A pattern under `projects` in the root `axle.toml` doesn't match any folder that holds an `axle.toml`. Folders that are already workspace packages don't count, and neither do `node_modules` and `.git`. This is allowed, but often means a typo or a folder that was moved.

## How to fix it

Fix or remove the pattern, or add an `axle.toml` with a `name` to the folder. If the folder will get a project later, you can ignore the warning. [Projects](/docs/reference/configuration/#projects) explains what the file needs.
