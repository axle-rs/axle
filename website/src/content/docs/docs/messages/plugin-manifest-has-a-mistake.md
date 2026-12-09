---
title: "A plugin's axle-plugin.toml has a mistake"
description: 'What "the axle-plugin.toml of the plugin has a mistake" means and how to fix it.'
sidebar:
    order: 62
---

```text
error: the axle-plugin.toml of the plugin reports has a mistake: command needs at least the program to run
hint: Update the plugin, or tell its authors.
```

## Why it happens

Every plugin has an `axle-plugin.toml` with its `name`, the `protocol` version it speaks and the `command` that starts it. Axle couldn't read that file: a key is missing, has the wrong type, or `command` is empty.

## How to fix it

A plugin's `axle-plugin.toml` looks like this:

```toml
name = "reports"
protocol = 1
command = ["node", "index.js"]
```

If you wrote the plugin, fix the file. Otherwise update the plugin, or tell its authors with the message Axle printed.
