---
title: Footprints
description: Let Axle Cloud remember the files each task reads on CI, so a task runs again only when one of them changes.
---

A task's footprint is the set of files it read the last times it ran on CI. With Footprints on, CI hashes a task from its footprint instead of from everything its [inputs](/docs/reference/configuration/#inputs) declare, so a change to a file the task never opens no longer runs it again.

## Turn it on

Open the repository in Axle Cloud, then Footprints under Repository settings, and switch on Follow footprints. An owner or admin can change it. Nothing changes in `axle.toml`.

Footprints work for runs that:

- happen in CI, on Linux, where Axle can follow the files a task opens;
- use Axle Cloud as their [remote cache](/docs/reference/remote-cache/), with a token that may read. Recording needs a token that may write.

Runs on a laptop, on macOS and on Windows hash tasks from their declared inputs, as before.

## How a footprint is made

1. The first CI run after the switch runs each task as usual and notes every file of the repository it reads.
2. Axle sends those lists to Axle Cloud when the run ends.
3. The next CI run asks for them and hashes each task from its list. That hash differs from the first one, so each task runs once more and is stored under it.
4. From then on, a task comes from the cache unless a file in its footprint changed.

Every time a task really runs, Axle follows it again and adds any new file it read to its footprint. A footprint only grows, until someone forgets it.

## What still counts

A footprint narrows the files of a task, and nothing else. These always stay in a task's hash:

- every `package.json` and `axle.toml` among its declared inputs;
- a file added to the repository after the footprint was recorded, until a run shows whether the task reads it;
- the command, arguments, environment variables, runtime and installed package versions, and the hashes of the tasks it waits for.

A footprint belongs to one command on one operating system. Change a task's command or arguments and its footprint starts again.

## Staying correct

A task that reads a file its footprint didn't have yet, such as after a new import, has its result left out of the cache for that run. The file joins the footprint, and the next run stores the result under a hash that covers it. So a result is only ever stored under a hash that covers everything the task read.

## Read a footprint

The Footprints page lists each task with how many files it reads and how many of its declared files it leaves out. Open a task to see both lists.

Forget all clears every footprint of the repository. Each task is then followed afresh on its next CI run. Use it after a large restructuring, when footprints hold many files that no longer matter.

## When footprints can't be sent

A run whose footprints [can't be sent](/docs/messages/footprints-not-sent/) prints a warning. Its results aren't affected, and the next run records them again.
