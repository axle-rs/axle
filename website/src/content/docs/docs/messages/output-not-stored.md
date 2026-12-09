---
title: "An output couldn't be stored"
description: 'What "Axle couldn''t read a file to store it in the cache" means and how to fix it.'
sidebar:
    order: 38
---

```text
warning: @acme/ui#build: Axle couldn't read packages/ui/dist/index.js to store it in the cache: Access is denied. (os error 5)
hint: Check that the file can be read, then run axle again.
```

## Why it happens

The task passed, but Axle couldn't read one of the files it made, so it doesn't store the result. The task itself isn't affected; it runs again next time.

## How to fix it

Check that no other program has the file locked and that you can read it.
