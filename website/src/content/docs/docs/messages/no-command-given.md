---
title: 'No command was given'
description: 'What "no command was given" means and how to fix it.'
sidebar:
    order: 86
---

```text
error: no command was given
hint: Name the command to run in each package, such as axle exec -- npx tsc --noEmit.
```

## Why it happens

[`axle exec`](/docs/reference/exec/) runs one command in every chosen package's folder, and none was given.

## How to fix it

Put the command and its arguments after the options, ideally after `--` so Axle doesn't read the command's own options as its own:

```sh
axle exec --filter "./apps/*" -- npx tsc --noEmit
```
