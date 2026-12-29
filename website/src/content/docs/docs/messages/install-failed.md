---
title: "The dependencies didn't install"
description: 'What "install didn''t finish" means for axle create and axle generate, and how to fix it.'
sidebar:
    order: 130
---

```text
warning: pnpm install didn't finish: it stopped with exit code 1
hint: Fix what it printed, then run pnpm install in the new folder.
```

## Why it happens

[`axle create`](/docs/reference/create/) installs the new monorepo's dependencies with the package manager you chose, and [`axle generate`](/docs/reference/generate/) installs them after it changes a `package.json`, and the package manager stopped with an error. Its own output, printed just before, says why: often no connection to the registry, a Node.js version older than the template needs, or a package manager set to wait a few days before installing a new release, such as pnpm's `minimumReleaseAge` or Yarn's `npmMinimalAgeGate`.

When the package manager isn't installed at all, the message says `install didn't run: yarn isn't installed`, and the hint says to install it first.

The monorepo is created, or the generator's files written, all the same; only the dependencies are missing.

## How to fix it

Fix what the package manager printed, then install in the new folder:

```sh
cd my-shop
pnpm install
pnpm format
```

`axle create` formats the new files once the formatter is installed, so a monorepo with a `format` script needs it run once by hand. `axle create` lists both commands under `Next:`.
