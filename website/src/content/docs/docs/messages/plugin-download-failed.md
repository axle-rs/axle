---
title: "A plugin couldn't be downloaded"
description: 'What "couldn''t download the plugin" means and how to fix it.'
sidebar:
    order: 70
---

```text
error: couldn't download the plugin python from https://registry.npmjs.org/@axle-rs%2fplugin-python/1.0.0: http status: 404
hint: Check the network and the plugin's source under [plugins] in axle.toml, then run axle again.
```

## Why it happens

A plugin whose `source` is an npm package or an `https://` address is downloaded the first time Axle needs it on a computer, then kept in Axle's cache folder. This download failed: the computer is offline, a proxy or firewall blocked it, or nothing is at that address, such as a package version that was never published. npm packages come from `npm_config_registry` when it's set, as with npm itself.

## How to fix it

Check that the address in `source` opens, and that the package and version exist. On a network that needs a proxy or a private registry, set `npm_config_registry` to its address. Once a plugin is downloaded, Axle doesn't need the network for it again.
