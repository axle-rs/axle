---
title: "A plugin's rule is broken"
description: 'What a rule from a plugin, such as "(conformance/readme)", means and how to fix it.'
sidebar:
    order: 119
---

```text
error: packages/ui/package.json: has no README (conformance/readme)
hint: Add a README.md to packages/ui that says what ui is for.
```

## Why it happens

[`axle boundaries`](/docs/reference/boundaries/) asks every plugin that can `check` for the rules the repository breaks, and prints each one beside its own problems. The part in brackets names the plugin and its rule, here the `readme` rule of the [conformance plugin](/docs/official-plugins/conformance/). The plugin writes the message and, when it has one, the hint.

A plugin marks each rule an error or a warning. Errors make `axle boundaries` exit with 1; warnings are printed with `warning:` and don't.

## How to fix it

Do what the hint says, or change the rule in the plugin's settings under `[plugins.<name>]` in `axle.toml`: most plugins can turn a rule off, make it a warning, or limit it to some projects. The plugin's page says how.
