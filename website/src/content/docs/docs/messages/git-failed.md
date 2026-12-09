---
title: 'Git failed'
description: 'What "git diff failed" means and how to fix it.'
sidebar:
    order: 31
---

```text
error: git diff failed: unable to read tree 3f2a91c
hint: Check that git status works in this repository, then run axle again.
```

## Why it happens

Git stopped with an error that Axle doesn't recognise. The message names the Git command and repeats the first line Git printed.

## How to fix it

Run `git status` in the same folder. If it fails too, fix what it reports, such as a broken clone or a folder Git doesn't trust, then run Axle again.
