---
title: 'A read-only token cannot clean the remote cache'
description: 'What "the token may only read from the remote cache, so it can''t remove entries" means and how to fix it.'
sidebar:
    order: 132
---

```text
error: the token may only read from the remote cache at https://cache.example.com, so it can't remove entries
hint: Use a token whose access is rw, such as the one CI uploads with.
```

## Why it happens

[`axle cache clean --remote`](/docs/reference/cache/#the-remote-cache) asked `axle-server` to remove entries, and the server answered `403`: the token is one that may only read, such as a `dev:r:…` token in [`AXLE_SERVER_TOKENS`](/docs/reference/remote-cache/#running-axle-server). Removing entries takes the same access as uploading them.

## How to fix it

Run it with a token whose access is `rw`:

```sh
AXLE_REMOTE_CACHE_TOKEN="$CI_TOKEN" axle cache clean --remote
```

Or log in with one first with [`axle login`](/docs/reference/remote-cache/#logging-in).
