---
title: 'Two plugins give a package the same task'
description: 'What "both give a package a task" means and how to fix it.'
sidebar:
    order: 139
---

```text
warning: the plugins eslint and oxlint both give web a lint task, so it runs oxlint's command
hint: Give the task another name in one plugin's table in axle.toml, such as lint = "lint:oxlint" under [plugins.oxlint], or leave it out with false.
```

## Why it happens

Two [plugins](/docs/reference/plugins/) each add a task with the same name to one package or project, such as the ESLint and Oxlint plugins both adding `lint`. A package has only one task of a name, so the plugin listed later in `axle.toml` wins and the other plugin's command never runs.

## How to fix it

Most official plugins name their tasks in their settings. Give one of the tasks another name, so both run:

```toml
[plugins.oxlint]
lint = "lint:oxlint"
```

Or leave the task out of the plugin you don't want it from, with `lint = false`. A `lint` script in the package's own `package.json` wins over both plugins, so that also settles which command runs.
