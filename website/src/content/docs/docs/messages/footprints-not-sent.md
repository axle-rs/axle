---
title: "A run's footprints weren't sent"
description: 'What "Axle couldn''t send this run''s footprints" means and how to fix it.'
sidebar:
    order: 157
---

```text
warning: Axle couldn't send this run's footprints to https://cache.example.com: the server answered 503 Service Unavailable
hint: Check url under [cache.remote] and that the token may write. The tasks' results aren't affected; the footprints are recorded again on the next run.
```

## Why it happens

The repository has [Footprints](/docs/cloud/footprints/) switched on, so a CI run on Linux notes the files each task reads and sends the lists to the server when it ends. The server couldn't be reached, didn't answer within the timeout, or refused the request.

The run itself is unaffected: its tasks ran, their results are cached, and Axle's exit code is theirs.

## How to fix it

- Check that `url` under `[cache.remote]` is the address of the server that switched Footprints on.
- A slow network may need a longer `timeout` under `[cache.remote]`.
- If it keeps happening, the lists may be larger than the server takes: 2,000 tasks in one run, or 50,000 files for one task.

Nothing needs doing after one warning. The next CI run records the footprints again.
