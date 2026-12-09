---
title: 'No framework by that name'
description: 'What "axle generate app doesn''t know a framework" means and how to fix it.'
sidebar:
    order: 134
---

```text
error: axle generate app doesn't know a framework named rails
hint: Choose one of next, react, react-router, vue, nuxt, sveltekit, astro, angular, express, nestjs, expo, or copy one with --copy.
```

## Why it happens

[`axle generate app --with`](/docs/reference/generate/#new-apps) runs a framework's own tool, and it only knows the frameworks in its list. The name given isn't one of them. `axle generate package --with` knows only `library`.

## How to fix it

Give one of the names the hint lists:

```sh
axle generate app web --with react
```

For any other framework, run its own tool in `apps/`, or copy an app that's already set up the way you like with `--copy`.
