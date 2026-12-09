---
title: "Uploads to the remote cache didn't finish"
description: 'What "uploads to the remote cache didn''t finish" means and how to fix it.'
sidebar:
    order: 79
---

```text
warning: 3 uploads to the remote cache didn't finish within 30 seconds
hint: Check the network's speed to the remote cache. The tasks themselves ran; only these uploads were given up.
```

## Why it happens

Axle uploads results to the [remote cache](/docs/reference/remote-cache/) in the background while other tasks run. When the run ends, it waits up to 30 seconds for the uploads still going, then gives up on the rest so a slow network can't hold a build up.

## How to fix it

The tasks themselves ran and passed. Other machines will run those tasks once and upload them. If it happens often, check the network's speed to the server or bucket, or declare `outputs` so tasks don't store large files they don't need.
