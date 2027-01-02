---
title: 'A runner has no server'
description: 'What "the runner has no server to take jobs from" means and how to fix it.'
sidebar:
    order: 152
---

```text
error: the runner has no server to take jobs from
hint: Give it the server's address with --url, or set AXLE_REMOTE_CACHE_URL.
```

## Why it happens

[`axle runner`](/docs/reference/runners/) builds what a server queues. It doesn't read `axle.toml`, because it starts outside any repository, so the address has to come from `--url` or `AXLE_REMOTE_CACHE_URL`.

## How to fix it

- Pass the address, such as `axle runner --url https://cloud.example.com/o/acme`.
- Or set `AXLE_REMOTE_CACHE_URL` where the runner starts.
