---
title: "Axle couldn't write the graph"
description: 'What "Axle couldn''t write the graph" means and how to fix it.'
sidebar:
    order: 87
---

```text
error: Axle couldn't write the graph to docs/graph.html: The system cannot find the path specified. (os error 3)
hint: Check that the folder exists and can be written.
```

## Why it happens

[`axle graph`](/docs/reference/graph/) was asked to write the graph to a file, with `--output` or into `.axle/graph/` with `--web`, and the system refused: the folder doesn't exist, can't be written, or the disk is full.

## How to fix it

Create the folder first, or pick one you can write to, such as `axle graph --format html --output graph.html`. For `--web`, check that the repository's `.axle` folder can be written.
