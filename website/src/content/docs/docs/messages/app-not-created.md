---
title: "The framework's tool didn't create the app"
description: 'What "didn''t finish" means for axle generate app and how to fix it.'
sidebar:
    order: 135
---

```text
error: pnpm dlx create-vite@latest web --template react-ts --no-interactive didn't finish: it stopped with exit code 1
hint: Fix what it printed, then run axle generate app again.
```

## Why it happens

[`axle generate app --with`](/docs/reference/generate/#new-apps) runs the framework's own tool to create the app, and that tool failed, wasn't installed, or wrote no `package.json`. Its own output, printed above the error, says why. Often it couldn't download its package, or it was stopped with Ctrl+C.

## How to fix it

Fix what the tool printed, delete the folder if it left one, and run `axle generate app` again. To see the command without running it, add `--dry-run`.
