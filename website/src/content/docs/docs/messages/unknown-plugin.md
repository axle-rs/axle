---
title: "There's no plugin by that name"
description: 'What "there''s no plugin named that among the official and community plugins" means and how to fix it.'
sidebar:
    order: 74
---

```text
error: there's no plugin named cobol among the official and community plugins
hint: Run axle plugins to see them, or give a folder, npm:<package> or an https:// address of a .tar.gz.
```

## Why it happens

`axle add` takes the name of a plugin from the official or community lists, or where a plugin is. This name isn't in either list, and isn't a folder in the repository.

## How to fix it

See which plugins there are:

```sh
axle plugins
```

To add a plugin that isn't listed, give where it is: `axle add ./tools/axle-cobol`, `axle add npm:axle-plugin-cobol` or `axle add https://example.com/axle-cobol.tar.gz`.
