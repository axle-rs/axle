---
title: "A name isn't one package's task"
description: 'What "isn''t one package''s task" means and how to fix it.'
sidebar:
    order: 42
---

```text
error: build isn't one package's task
hint: Name the package and the script, such as axle why miss web#build.
```

## Why it happens

`axle why miss` explains a single task, so it needs both the package and the script. `build` alone means the build of every package.

## How to fix it

Name the package too, such as `axle why miss web#build`. A script of the root `package.json` is `//#build`.
