---
title: Runs and insights
description: Every run's tasks, logs and timings in the Axle Cloud dashboard, and how the cache does for each repository over time.
---

A run is one `axle run` whose report reached Axle Cloud. Runs come from CI and from people's own machines; the dashboard marks which.

## The list

Runs lists every run of the organization, newest first, and a repository's page lists its own. Each row shows what ran, whether it passed, the branch and commit, who started it and how long it took. Filter by result, branch, author, where it ran and date, or search by commit and message.

## One run

A run's page has four views:

| View     | What it shows                                                                            |
| -------- | ---------------------------------------------------------------------------------------- |
| Summary  | The result, how many tasks came from the cache, the time it took and the time it saved   |
| Tasks    | Every task with its folder, result, start and duration; pick one to read what it printed |
| Graph    | The tasks and what each waited for                                                       |
| Timeline | When each task ran, side by side                                                         |

A task that ran says why: its files changed, a task it depends on ran again, or the cache had no entry for it.

Task logs are kept unless Keep task logs is off under General, in which case a run shows which task failed but not what it printed. A repository can also leave them out itself, as the [run reports](/docs/reference/remote-cache/#run-reports) section describes.

## A repository over time

A repository's page charts its runs per day, its cache hit rate and the time the cache saved, for the period you pick. Its Tasks view ranks the tasks by total time, with how often each one hit the cache and how often it failed, which is where to look for what to speed up first.

With a CI minute price set under General, the time saved also shows as money.

## How long runs are kept

Keep data for, under General, sets how many days runs and cache entries are kept. Older ones are removed.
