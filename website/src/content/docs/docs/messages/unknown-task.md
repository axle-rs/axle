---
title: 'No package has that script'
description: 'What "no package has that script" means and how to fix it.'
sidebar:
    order: 12
---

```text
error: no package has a script named biuld
hint: Did you mean build?
```

## Why it happens

No `package.json` in the repository has a script with that name, or, for a task such as `web#build`, that package doesn't have it.

## How to fix it

Check the spelling, or run `axle list` to see every script. A script that only the root `package.json` has is run as `//#name`.
