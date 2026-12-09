---
title: 'No task was named'
description: 'What "no task was named" means and how to fix it.'
sidebar:
    order: 21
---

```text
error: no task was named
hint: Name at least one script, such as axle run build.
```

## Why it happens

`axle run` and `axle watch` need to know which scripts you mean, and `axle why miss` which task. For `axle why miss`, the hint is "Name a task, such as axle why miss web#build."

## How to fix it

Name at least one script, such as `axle run build`.
