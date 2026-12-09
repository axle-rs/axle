---
title: A generated file is already there
description: 'What "is already there" means when generating, and how to fix it.'
sidebar:
    order: 93
---

```text
error: packages/web/src/date-picker.tsx is already there
hint: axle generate never overwrites a file. Move or delete it, or give other values, then run axle generate again. Nothing was written.
```

## Why it happens

[`axle generate`](/docs/reference/generate/) never changes a file that already exists, so that running a generator can't lose your work. One of the files it would write is there, perhaps from an earlier run with the same values. A `.gitignore` is the exception: a generator adds the lines it's missing to the one that's there.

## How to fix it

Give other values, such as another name, or `--folder` to write somewhere else. If you mean to start the file again, move or delete it first. `--dry-run` shows every file a generator would write.
