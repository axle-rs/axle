---
title: "A name isn't a task"
description: 'What "a name isn''t a task" means and how to fix it.'
sidebar:
    order: 26
---

```text
error: "#build" isn't a task
hint: Name a script such as build, or one package's script such as web#build.
```

## Why it happens

The name is empty, or one side of its `#` is.

## How to fix it

Name a script, such as `build`, or a package and a script, such as `web#build`. A script of the root `package.json` is `//#build`.
