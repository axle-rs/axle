---
title: 'A cache entry is damaged'
description: 'What "the cache entry is damaged" means and how to fix it.'
sidebar:
    order: 36
---

```text
warning: @acme/ui#build: the cache entry 3f9c0a1e… is damaged: meta.json doesn't parse: EOF while parsing an object at line 1 column 120
hint: Axle removed the damaged entry and ran the task. If this happens often, check the disk.
```

## Why it happens

Axle found a stored result for the task, but couldn't read it. The file may have been cut short by a full disk or a crash, or changed by another program.

## How to fix it

Nothing is needed for one damaged entry: Axle removes it, runs the task and stores a new result. If it keeps happening, check the disk, or empty the cache with `axle cache clean`.
