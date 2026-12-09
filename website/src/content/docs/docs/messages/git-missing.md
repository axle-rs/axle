---
title: "Git isn't installed"
description: 'What "Git isn''t installed" means and how to fix it.'
sidebar:
    order: 28
---

```text
error: Git isn't installed
hint: Install Git from https://git-scm.com, then run axle again.
```

## Why it happens

Axle finds what changed, imports repositories and makes releases by running `git`, and there is no `git` on your `PATH`.

## How to fix it

Install Git from [git-scm.com](https://git-scm.com), and check that `git --version` works in the same terminal. Only `axle affected`, `axle why affected`, `axle import`, `axle release`, `--affected` and Git ranges such as `[main]` need it.
