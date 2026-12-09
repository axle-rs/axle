---
title: "An output couldn't be put back"
description: 'What "Axle couldn''t put back a file from the cache" means and how to fix it.'
sidebar:
    order: 37
---

```text
warning: @acme/ui#build: Axle couldn't put back packages/ui/dist/index.js from the cache: Access is denied. (os error 5)
hint: Check that the file isn't open in another program and can be written.
```

## Why it happens

The task's result was in the cache, but writing one of its output files failed, so Axle runs the task instead. On Windows this usually means another program, such as an editor, a dev server or a virus scanner, has the file open.

## How to fix it

Close the program that holds the file, or check the folder's permissions. The next run puts the outputs back as usual.
