---
title: "A run's report wasn't sent"
description: 'What "Axle couldn''t send the run''s report" means and how to fix it.'
sidebar:
    order: 143
---

```text
warning: Axle couldn't send the run's report to https://cache.example.com: the server doesn't keep run reports
hint: Check url under [cache.remote], the token from axle login or AXLE_REMOTE_CACHE_TOKEN, and that the server keeps run reports. The tasks' results aren't affected.
```

## Why it happens

`reports = true` is set under `[cache.remote]` in `axle.toml`, or `AXLE_REMOTE_CACHE_REPORTS` is set, so Axle [sends a report of each run](/docs/reference/remote-cache/#run-reports) to the server once the run ends. The server couldn't be reached, didn't answer within the timeout, refused the token, or doesn't keep run reports, as `axle-server` itself doesn't.

The run itself is unaffected: its tasks ran, their results are cached, and Axle's exit code is theirs.

## How to fix it

- Check that `url` under `[cache.remote]` is the address of a server that keeps the history of runs.
- A refused token needs `axle login` again, or a new `AXLE_REMOTE_CACHE_TOKEN` in CI. A token that may only read can't send reports.
- A slow network may need a longer `timeout` under `[cache.remote]`.

To stop sending reports, take `reports` out of `axle.toml` or set `AXLE_REMOTE_CACHE_REPORTS=false`.
