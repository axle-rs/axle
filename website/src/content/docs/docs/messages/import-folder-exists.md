---
title: 'The import folder is already there'
description: 'What "is already there" means for axle import and how to fix it.'
sidebar:
    order: 99
---

```text
error: packages/billing is already there
hint: axle import brings a repository into a new folder. Choose another, or move this one first.
```

## Why it happens

[`axle import`](/docs/reference/import/) puts the other repository's files in a folder of their own, and a file or folder with that name already exists. Axle doesn't mix the two, so nothing is overwritten.

## How to fix it

Give another folder, or move or delete the one that's there and commit that first.
