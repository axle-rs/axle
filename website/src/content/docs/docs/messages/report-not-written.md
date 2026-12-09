---
title: "The run report couldn't be written"
description: 'What "Axle couldn''t write the run report" means and how to fix it.'
sidebar:
    order: 43
---

```text
warning: Axle couldn't write the run report .axle/runs/1796301234567.json: Access is denied. (os error 5)
hint: Check that the repository's folder can be written.
```

## Why it happens

`--summarize` writes a report and a page that shows it into the `.axle/runs` folder of the repository once the run ends, and that failed. The tasks have already run, and Axle's exit code is still theirs; only the report is missing.

## How to fix it

Check that you can write to the repository's folder and to `.axle` in it, and that the disk isn't full.
