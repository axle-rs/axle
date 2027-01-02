---
title: 'A server refused a runner'
description: 'What "the server gave the runner no job" and "the server didn''t take the job''s result" mean and how to fix them.'
sidebar:
    order: 153
---

```text
error: the server gave the runner no job: the server refused the token
hint: Set AXLE_REMOTE_CACHE_TOKEN to a token of the organization whose jobs this machine runs.
```

## Why it happens

[`axle runner`](/docs/reference/runners/) asked its server for a job, or sent one's result, and the server said no. The text after the colon is the server's reason.

## How to fix it

- **The server refused the token:** set `AXLE_REMOTE_CACHE_TOKEN` to a token that may write, made for the same organization or team as `--url`.
- **The server doesn't hand out jobs:** check `--url`. It must be the address of a server that builds repositories. `axle-server` stores cache entries only.
- **Another version of the runner protocol:** update Axle on the machine to the version the server asks for.
