---
title: 'A plugin has no setting with that name'
description: 'What "the plugin has no setting named" means and how to fix it.'
sidebar:
    order: 142
---

```text
warning: the plugin oxlint has no setting named lnit, so it's ignored
hint: Check its name in [plugins.oxlint] in axle.toml; the plugin's settings are `lint`.
```

## Why it happens

A plugin's table in `axle.toml` holds `source`, `hash`, `timeout` and the plugin's own settings. The plugin lists the names of its settings in its `axle-plugin.toml`, and this key isn't among them, so the plugin never reads it. That's usually a misspelling, such as `lnit` for `lint`, or a setting meant for another plugin. A plugin that lists `settings = []` takes none.

Nothing else changes: the plugin runs with the settings it knows. A plugin that doesn't list its settings isn't checked.

## How to fix it

Rename the key to the setting you meant, from the list in the hint or the plugin's page, such as the [Oxlint plugin's settings](/docs/official-plugins/oxlint/#settings), or take it out.
