---
title: 'A plugin failed'
description: 'What "the plugin failed" means and how to fix it.'
sidebar:
    order: 67
---

```text
error: the plugin python failed while finding projects: pyproject.toml has no [tool.uv.workspace]
hint: Check the settings under [plugins.python] in axle.toml. If they're right, update the plugin, or tell its authors.
```

## Why it happens

The plugin answered with an error of its own instead of a result. Its message, after the colon, says what it couldn't do. When the plugin fails while finding projects or in its before hook, nothing runs. When it fails while writing its report or in its after hook, the run has already happened, so Axle only warns.

## How to fix it

Follow the plugin's message: it usually names a file of the repository, or one of its own settings in `axle.toml` that is misspelled or has the wrong kind of value. If the message doesn't make sense, update the plugin, or tell its authors.
