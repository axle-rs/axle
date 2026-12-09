---
title: "A dependency named in axle.toml doesn't exist"
description: 'What "implicitDependencies names a package that isn''t in this repository" means and how to fix it.'
sidebar:
    order: 52
---

```text
error: implicitDependencies in services/worker/axle.toml:2 names apu, which isn't a package or project in this repository
hint: Did you mean api?
```

## Why it happens

`implicitDependencies` in a package's or project's `axle.toml` lists a name that no package or project in the repository has. The message names the file and line of the list. An entry starting with `!`, which removes a dependency, must name one that exists too.

## How to fix it

Fix the name, or remove the entry. `axle list` shows every package and project with its name. A project's name comes from `name` in its `axle.toml`, and a package's from its `package.json`.
