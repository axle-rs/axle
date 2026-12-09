---
title: "A plugin's project clashes with another"
description: 'What "the plugin found a project, but another project already has that name" means and how to fix it.'
sidebar:
    order: 69
---

```text
error: the plugin python found a project web, but another project already has that name
hint: Rename or move one of the two, or change the plugin's settings so it leaves that folder alone.
```

## Why it happens

Every project needs its own name and folder. A plugin found a project whose name or folder is already taken by a workspace package, a project listed under `projects` in `axle.toml`, or a project another plugin found. A plugin never replaces what Axle already knows.

## How to fix it

Rename one of the two, or move it to its own folder. If the plugin shouldn't look in that folder at all, check its settings under `[plugins.<name>]` for a way to leave folders out.
