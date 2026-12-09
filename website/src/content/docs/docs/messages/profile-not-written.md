---
title: "The profile couldn't be written"
description: 'What "the profile couldn''t be written" means and how to fix it.'
sidebar:
    order: 22
---

```text
error: couldn't write the profile to out/run.json: No such file or directory (os error 2)
hint: Check that the folder exists and that you can write to it.
```

## Why it happens

The file after `--profile` couldn't be created, so Axle didn't start the run. If it can't be written once the run has ended, such as on a full disk, the exit code of a failed script stays.

## How to fix it

Create the folder, or choose another place.
