---
title: "There's no generator by that name"
description: 'What "there''s no generator named" means and how to fix it.'
sidebar:
    order: 89
---

```text
error: there's no generator named widget
hint: Run axle generate to list the generators.
```

## Why it happens

[`axle generate`](/docs/reference/generate/) was given a generator that isn't built in, listed under `[generators]` in the root `axle.toml`, or shipped by a plugin in `[plugins]`. A plugin's generators are named after it, as `<plugin>:<generator>`.

## How to fix it

Run `axle generate` with no generator to list every one, and check the spelling. For a generator of your own, add it under [`[generators]`](/docs/reference/configuration/#generators).
