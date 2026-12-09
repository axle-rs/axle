---
title: 'Unknown argument'
description: 'What "unknown argument" means and how to fix it.'
sidebar:
    order: 9
---

```text
error: unknown argument '--jsn'
hint: Did you mean --json? Run axle list --help to see what it takes.
```

## Why it happens

Axle didn't recognise a command or option, usually because of a typo. For a command it says "unknown command" instead. When a command or option is close to what was typed, the hint names it.

## How to fix it

Check the spelling, or run `axle --help` or see the [options overview](/docs/reference/) for what you can use.
