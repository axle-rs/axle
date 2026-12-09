---
title: 'A command needs an argument'
description: 'What "axle import needs <REPOSITORY>" and similar messages mean and how to fix them.'
sidebar:
    order: 111
---

```text
error: axle import needs <REPOSITORY>
hint: Run axle import --help to see what it takes.
```

## Why it happens

The command can't do anything without the argument the message names, and it wasn't given. Here [`axle import`](/docs/reference/import/) wasn't told which repository to bring in.

## How to fix it

Give the argument. `--help` after any command lists what it takes, and the [options overview](/docs/reference/) links to each command's page:

```sh
axle import --help
```
