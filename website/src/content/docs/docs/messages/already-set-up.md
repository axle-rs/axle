---
title: A package is already set up
description: 'What "already has … so generator … would clash with it" means, and how to fix it.'
sidebar:
    order: 94
---

```text
error: packages/web already has oxlint.config.mts, so generator oxlint:setup would clash with it
hint: Keep what packages/web has, or delete oxlint.config.mts first and run the generator again. Nothing was written.
```

## Why it happens

A setup generator, such as `oxlint:setup` or `prettier:setup`, adds a tool to a package. The package already has a config file for that tool, here one that uses the repository's config package, or for a tool that does the same job, such as Playwright's for `cypress:setup` or Vitest's for `jest:setup`. A second setup would only clash with it, as both would want the same script. A generator lists these files under [`conflicts`](/docs/crafting-your-repository/writing-generators/#a-tool-in-a-package) in its `generator.toml`.

Some tools work without a config file, so the message can name a dependency instead:

```text
error: packages/utils already uses vitest, so generator jest:setup would clash with it
hint: Keep what packages/utils has, or take vitest out of its package.json first and run the generator again. Nothing was written.
```

Here the package tests with Vitest, and Jest would run the same test files.

## How to fix it

Nothing needs fixing if the setup the package has is the one you want. To replace it with the generator's, delete the file the message names, or take the dependency it names out of the package's `package.json`, then run `axle generate` again. `--dry-run` shows what it would write.
