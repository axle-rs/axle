---
title: 'axle.toml has no [ci] section'
description: 'What "axle.toml has no [ci] section that names tasks" means in a build''s log and how to fix it.'
sidebar:
    order: 154
---

```text
error: axle.toml has no [ci] section that names tasks, so there is nothing to build
hint: Add [ci] with the tasks to run to the root axle.toml, then push again.
```

## Why it happens

A server queued a build of the repository, and [`axle runner`](/docs/reference/runners/) checked the commit out. It then looked for what to run in the `[ci]` section of the root `axle.toml`, and found no such section, or one whose `tasks` is empty. The job fails, and the build with it.

## How to fix it

Add the section to the root `axle.toml`, commit it and push:

```toml
[ci]
setup = "pnpm install --frozen-lockfile"
tasks = ["build", "test"]
```

It's read from the root file alone, before the setup command runs, so a preset can't provide it. [The `[ci]` reference](/docs/reference/configuration/#ci) has every setting.
