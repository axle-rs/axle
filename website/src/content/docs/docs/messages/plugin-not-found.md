---
title: "A plugin isn't where axle.toml says"
description: 'What "the plugin isn''t in that folder" means and how to fix it.'
sidebar:
    order: 61
---

```text
error: the plugin python isn't in E:/repo/tools/python: there is no axle-plugin.toml there
hint: Check the source of the plugin under [plugins] in axle.toml.
```

## Why it happens

Each plugin under `[plugins]` in the root `axle.toml` has a `source`, the folder the plugin is in, relative to the repository root. Axle looked in that folder for the plugin's `axle-plugin.toml` and found none. Usually the path has a typo, or the folder was moved or never committed.

## How to fix it

Point `source` at the folder that holds `axle-plugin.toml`:

```toml
[plugins.python]
source = "./tools/axle-python"
```

If the repository no longer uses the plugin, remove its `[plugins.<name>]` table.
