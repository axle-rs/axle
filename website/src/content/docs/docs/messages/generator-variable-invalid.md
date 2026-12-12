---
title: A value doesn't fit a generator
description: 'What "can''t be … for generator" means and how to fix it.'
sidebar:
    order: 92
---

```text
error: "button" can't be name for generator component: it must match [A-Z][A-Za-z0-9]*
hint: Give another value with --set name=<value>.
```

## Why it happens

A value given to [`axle generate`](/docs/reference/generate/) was refused before anything was written, because:

- it doesn't match the variable's `pattern`, or isn't one of its `choices`; for a `pattern`, the message adds the variable's `help`, which should say what fits;
- it's empty;
- `--set` names a variable the generator doesn't have (the message then says `generator component has no variable named colour` and lists the ones it has), or wasn't written as `<variable>=<value>`;
- `name` was given both as the argument and with `--set`;
- for the `package` generator, a package with that name is already in the workspace.

## How to fix it

Give a value that fits what the message says. `axle generate` in a terminal shows each variable's question and choices, and asks again when an answer doesn't fit.
