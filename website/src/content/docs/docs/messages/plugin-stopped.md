---
title: 'A plugin stopped'
description: 'What "the plugin stopped while finding projects" means and how to fix it.'
sidebar:
    order: 64
---

```text
error: the plugin python stopped while finding projects
hint: It printed:
Traceback (most recent call last):
  ...
ModuleNotFoundError: No module named 'tomllib'
```

## Why it happens

The plugin's program exited before it answered Axle's question, usually because it crashed. Axle shows the last lines the plugin wrote to standard error, which tend to say why.

## How to fix it

Read what the plugin printed. A missing module or the wrong version of a runtime is fixed by installing what the plugin needs; a crash on one of the repository's files may mean that file has a mistake. Otherwise update the plugin, or tell its authors with the message Axle printed.
