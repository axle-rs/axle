---
title: "A generator's plugin isn't added"
description: 'What "the plugin isn''t added to axle.toml, so its generators can''t run" means and how to fix it.'
sidebar:
    order: 140
---

```text
error: the plugin vue isn't added to axle.toml, so its generators can't run
hint: Run axle add vue first, or run axle generate again with --add to add it.
```

## Why it happens

`axle generate` was given a generator of an official or community [plugin](/docs/reference/plugins/), such as `vue:app`, or `--with vue:app`, but the repository's `axle.toml` doesn't list that plugin. In a terminal, Axle asks whether to add it first; this error comes when there's no terminal to ask in, with `--json` or `--dry-run`, or when the answer was no.

## How to fix it

Add the plugin, then run the generator:

```sh
axle add vue
axle generate vue:app web
```

Or add it and run the generator in one go:

```sh
axle generate vue:app web --add
```
