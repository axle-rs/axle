---
title: 'No package was named'
description: 'What "no package was named" means and how to fix it.'
sidebar:
    order: 34
---

```text
error: no package was named
hint: Name a package, such as axle show web.
```

```text
error: no package or task was named
hint: Name a package or one package's task, such as axle why affected web or axle why affected web#build.
```

## Why it happens

`axle show` shows one package, and `axle why affected` explains one package or task, and none was given.

## How to fix it

Add the package's name from its `package.json`, such as `axle show @acme/web`, or one package's task, such as `axle why affected @acme/web#build`. To see every affected package, run `axle affected`.
