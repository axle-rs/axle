---
title: 'There is no terminal to ask in'
description: 'What "there''s no terminal to ask in" means and how to fix it.'
sidebar:
    order: 131
---

```text
error: there's no terminal to ask whether to remove every entry of the team default from the remote cache at https://cache.example.com
hint: Add --yes to remove them without asking.
```

## Why it happens

[`axle cache clean --remote`](/docs/reference/cache/#the-remote-cache) asks before it removes entries that other machines share. It ran where nothing can answer, such as in CI or with its input piped from a file, so it stopped and removed nothing.

## How to fix it

Add `--yes` once you're sure, to remove them without asking:

```sh
axle cache clean --remote --yes
```
