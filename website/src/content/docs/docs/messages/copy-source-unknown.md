---
title: "There's nothing to copy there"
description: 'What "there''s no package named" means for axle generate app --copy and how to fix it.'
sidebar:
    order: 136
---

```text
error: there's no package named web-old in the workspace, and no folder with a package.json there
hint: Give a package's name, its folder, or a GitHub address.
```

## Why it happens

[`axle generate app --copy`](/docs/reference/generate/#new-apps) copies a package that's already there. What it was given isn't the name of a workspace package, a folder holding a `package.json`, or the address of a folder on GitHub. A GitHub folder that holds no `package.json` stops it too.

## How to fix it

Give the package's name, its folder, or its address on GitHub:

```sh
axle generate app admin --copy web
axle generate app admin --copy apps/web
axle generate app admin --copy https://github.com/owner/repository/tree/main/apps/web
```
