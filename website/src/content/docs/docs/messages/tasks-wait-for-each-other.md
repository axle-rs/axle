---
title: 'Tasks wait for each other'
description: 'What "tasks wait for each other" means and how to fix it.'
sidebar:
    order: 15
---

```text
error: these tasks wait for each other, so none can start: a#build → b#build → a#build
hint: Remove one of these dependencies, or move what both packages share into a third one.
```

## Why it happens

Packages depend on each other in a circle and more than one of them has the script, so there is no order that works.

## How to fix it

Remove a dependency from the circle, or move what both packages need into a third package.
