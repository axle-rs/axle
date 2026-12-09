---
title: 'A plugin by that name is already added'
description: 'What "axle.toml already has a plugin named" means and how to fix it.'
sidebar:
    order: 75
---

```text
error: axle.toml already has a plugin named python
hint: Remove its [plugins.<name>] table first, or give this one another name with --name.
```

## Why it happens

`axle add` writes a `[plugins.<name>]` table into the root `axle.toml`, named after the plugin, and the file already has one by that name. `axle add` never replaces a plugin you already chose.

## How to fix it

To change the plugin's version or source, remove its `[plugins.<name>]` table and run `axle add` again. To use two plugins that call themselves the same, add the second under another name:

```sh
axle add ./tools/python-legacy --name python-legacy
```
