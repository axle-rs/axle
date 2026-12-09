---
title: "A plugin couldn't start"
description: 'What "the plugin couldn''t start its command" means and how to fix it.'
sidebar:
    order: 63
---

```text
error: the plugin python couldn't start uv: it isn't on the PATH
hint: Check that uv is installed and on the PATH.
```

## Why it happens

Axle starts a plugin by running the `command` in its `axle-plugin.toml`, in the plugin's folder. The program that command names isn't installed, isn't on the `PATH`, or the system refused to run it. A program written with a `/` or `\` is a path inside the plugin's folder rather than one on the `PATH`.

## How to fix it

Install the program the plugin needs, such as Node.js or uv, and check that it runs in the same terminal:

```sh
uv --version
```

In CI, install it in a step before Axle runs.
