---
title: 'Axle carried on without a plugin'
description: 'What "Axle carried on without the plugin" means and how to fix it.'
sidebar:
    order: 118
---

```text
warning: Axle carried on without the plugin python, so its projects and tasks are missing: the plugin python stopped while finding projects
hint: It printed:
Traceback (most recent call last):
  ...
ModuleNotFoundError: No module named 'tomllib'
```

## Why it happens

A plugin that finds projects, tasks or dependencies failed while Axle read the repository: it's missing, has the wrong hash, couldn't start, crashed, took too long or answered with a mistake. The part after the colon is the error itself, with its own page under Messages, and the hint is that error's hint.

Commands that only read the repository carry on without that plugin, so the rest of it stays usable: [`axle list`](/docs/reference/list/), [`axle graph`](/docs/reference/graph/), [`axle show`](/docs/reference/show/), `axle cache status`, the [editor extensions](/docs/getting-started/editor-integration/) through `axle daemon` and `axle lsp`, and the MCP server's tools that read. The language server shows this warning on the plugin's table in the root `axle.toml`.

Commands whose answer would be wrong without the plugin's projects stop with the error instead: `axle run`, `axle watch`, `axle affected`, `--affected` with any command, `axle boundaries`, `axle sync`, `axle prune`, `axle release`, `axle generate` and `axle why miss`. A project that silently goes missing could let CI pass when it shouldn't.

## How to fix it

Fix what the error says; its page explains each case. Until then, the plugin's projects and tasks are missing from everything that carried on.
