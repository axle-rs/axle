---
title: 'A script starts itself'
description: 'What "a script starts itself" means and how to fix it.'
sidebar:
    order: 19
---

```text
error: //#build starts axle, which would run //#build again without end
hint: Change that script so it doesn't run itself through axle.
```

## Why it happens

A script that Axle is running called Axle for the same task, so it would never end.

## How to fix it

Change the script to run other tasks. A root `build` script that runs `axle run build` is fine as long as you start it with your package manager, not as `//#build`.
