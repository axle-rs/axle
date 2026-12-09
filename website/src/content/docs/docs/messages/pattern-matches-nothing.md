---
title: 'A pattern matches no package'
description: 'What "a pattern matches no package" means and how to fix it.'
sidebar:
    order: 8
---

```text
warning: the pattern "tools/*" in package.json doesn't match any folder with a package.json, so it adds no packages
hint: Fix or remove the pattern, or leave it if the folder will get packages later.
```

## Why it happens

A workspace pattern doesn't match any folder that has a `package.json`. This is allowed, but often means a typo or a folder that was moved. A new repository with no packages yet, such as one whose `apps/*` and `packages/*` are still empty, doesn't get it, and neither does a pattern whose folder isn't there yet, such as `apps/*` before the first app. Nor does a pattern whose folder holds projects in other languages, such as a Cargo crate, a Go module or a .NET project, which a [plugin](/docs/reference/plugins/) finds instead.

## How to fix it

Fix or remove the pattern. If the folder will get packages later, you can ignore the warning.
