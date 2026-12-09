---
title: 'There is no package with that name'
description: 'What "there is no package with that name" means and how to fix it.'
sidebar:
    order: 13
---

```text
error: there is no package named webb
hint: Did you mean web?
```

## Why it happens

A `--filter`, a task such as `webb#build`, `axle why affected webb`, `axle affected --exit-code webb` or `axle prune webb` names a package that isn't in the repository. For [`axle release add`](/docs/reference/release/#versions-from-change-files), the package also needs a `version` in its `package.json`.

## How to fix it

Use the `name` from the package's `package.json`, not its folder. To select by folder, write it as `./apps/web`.
