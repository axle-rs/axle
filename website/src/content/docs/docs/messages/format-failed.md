---
title: "The new files weren't formatted"
description: 'What "the format task didn''t finish" means for axle create and axle generate, and how to fix it.'
sidebar:
    order: 141
---

```text
warning: the format task didn't finish: it stopped with exit code 1
hint: Fix what it printed, then run axle run format in the new folder.
```

## Why it happens

After installing the dependencies, [`axle create`](/docs/reference/create/) runs the new monorepo's `format` task once, so its files follow the formatter you chose from the first commit, and [`axle generate`](/docs/reference/generate/#after-writing) runs the `format` task of each package it wrote to. The formatter stopped with an error, and its output, printed just before, says why: often a file it can't read.

The monorepo is created, or the generator's files written, all the same; only some files may not be formatted yet.

## How to fix it

Fix what the formatter printed, then format in the new folder:

```sh
cd my-shop
axle run format
```
