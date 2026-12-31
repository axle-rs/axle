---
title: 'A distributed build has no key'
description: 'What "the build has no key for the agents to find it by" means and how to fix it.'
sidebar:
    order: 144
---

```text
error: the build has no key for the agents to find it by
hint: Give the same --build-key to axle run --distributed and to axle agent, or set AXLE_BUILD_KEY. On GitHub Actions, GitLab CI, Bitbucket Pipelines, Azure Pipelines, Buildkite and CircleCI, Axle uses the run's own id.
```

## Why it happens

The job that starts a [distributed build](/docs/reference/distributed-builds/) and its agents find each other by [a key](/docs/reference/distributed-builds/#the-builds-key). On the CIs the hint names, Axle takes it from the CI run's id. This run is somewhere else, such as on your machine or another CI, and no key was given.

## How to fix it

Give every job the same key:

```sh
axle run build --distributed --build-key nightly-482
axle agent --key nightly-482
```

`AXLE_BUILD_KEY` does the same for both commands. Use a new key for each build, such as the CI's own build number.
