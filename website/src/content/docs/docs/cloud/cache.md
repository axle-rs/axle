---
title: Cache
description: See what an organization's remote cache stores, how often it is used, and clear entries in Axle Cloud.
---

The Cache page shows how much the organization stores, how often runs find what they look for, and the latest entries.

## Storage areas

Runs on a repository's main branch store into the organization's shared cache. A run on any other branch or pull request reads the shared cache and stores into an area of its own, so it can't replace what the main branch stored. A pull request built by Axle CI gets the same, on Axle Cloud's machines and on your own. The page lists each area with its size.

The main branch is `main` unless the repository's entry under [Trusted CI](/docs/cloud/trusted-ci/) names another.

## Entries

Latest entries lists what was stored most recently, with the task, the repository and the size. Search by task, repository or hash. An entry appears once a run with a read-and-write token stores its outputs.

## Clearing

An owner or admin can remove one entry, or clear everything older than 7, 30 or 90 days. A removed entry is gone for good, and the next run of its task runs it again.

Entries older than Keep data for, under General, are removed without anyone asking.
