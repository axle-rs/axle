---
title: 'A file Axle writes for the run counts as an input'
description: 'What "is in the repository and Git doesn''t ignore it" means and how to fix it.'
sidebar:
    order: 118
---

```text
warning: run.log is in the repository and Git doesn't ignore it, so tasks count it as an input and miss the cache on the next run
hint: Write it under .axle, or outside the repository, or add it to .gitignore.
```

## Why it happens

The file given with `--log-file` or `--profile`, `logFile` under `[run]` in `axle.toml` or `AXLE_LOG_FILE` is inside the repository, and nothing in `.gitignore` leaves it out. A task's inputs are the files of its package and, unless `globalInputs` narrows them, the files outside every package, so the file this run writes changes the hash of the tasks that count it. The next run then runs them again instead of replaying them from the cache.

## How to fix it

Write the file where it isn't an input:

```sh
axle run build --log-file .axle/run.log
```

Axle never counts the `.axle` folder. A path outside the repository works too, and so does adding the file to `.gitignore`, since files Git ignores aren't inputs.
