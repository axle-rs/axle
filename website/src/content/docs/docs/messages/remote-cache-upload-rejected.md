---
title: "The remote cache didn't take an entry"
description: 'What "the remote cache didn''t take an entry" means and how to fix it.'
sidebar:
    order: 80
---

```text
warning: the remote cache didn't take an entry: the entry is larger than the server takes
hint: Raise the server's limit, such as AXLE_SERVER_MAX_ENTRY for axle-server, or declare outputs that leave large files out.
```

## Why it happens

The server answered `413`: the task's entry, its outputs and log compressed, is larger than it accepts. `axle-server` takes entries up to 1 GB unless `AXLE_SERVER_MAX_ENTRY` says otherwise. Only that task's upload is skipped, and the run goes on.

## How to fix it

Raise the limit on the server, such as `AXLE_SERVER_MAX_ENTRY=4GB` for [`axle-server`](/docs/reference/remote-cache/#running-axle-server), or declare the task's [`outputs`](/docs/reference/configuration/#tasks) so they leave out files it doesn't need to store, such as source maps.
