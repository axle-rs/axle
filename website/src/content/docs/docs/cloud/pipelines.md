---
title: Pipelines
description: Have Axle Cloud build a repository on every push, on your own machines or on its own.
---

A pipeline tells Axle Cloud what to build for one repository, and when. A push queues a build, a machine checks the code out and runs it, and the result shows on the [Builds](/docs/cloud/builds/) page and on the commit. There's no workflow file to write.

## Add a pipeline

Under Organization, open Pipelines and choose Add a pipeline. Owners and admins can.

| Setting       | What it means                                                                       |
| ------------- | ----------------------------------------------------------------------------------- |
| Repository    | Its name, as `owner/name`.                                                          |
| Address       | Where to clone it from. Leave it empty when [GitHub is connected](#connect-github). |
| Setup command | What gets a fresh checkout ready, such as `pnpm install --frozen-lockfile`.         |
| Tasks to run  | What follows `axle run`, such as `build test`.                                      |
| Machines      | How many machines share a build's tasks, from 1 to 16.                              |
| Branches      | Pushes to these start a build. A name can hold one `*`, as in `release/*`.          |
| Pull requests | Whether a pull request's commits are built. Those from forks never are.             |

## Run it on your machines

A runner is a machine of yours that takes the builds the pipelines queue. Give it Git, Axle, whatever the repository needs to build, and a [token](/docs/cloud/tokens/) that may write:

```sh
AXLE_REMOTE_CACHE_TOKEN=<token> axle runner --url https://cloud.axlers.dev/o/<organization>
```

It builds one job at a time until it's stopped, each in a fresh folder that it deletes afterwards. A pipeline with three machines needs three runners free to go at full speed, and still finishes with one. The Pipelines page lists each runner, what it's building and when it was last seen. [`axle runner`](/docs/reference/runners/) has its options.

## Run it on Axle Cloud's machines

Where Axle Cloud has machines of its own, a pipeline has a switch for them. Each build then gets fresh machines that are thrown away when it ends, and their time counts as [agent minutes](/docs/cloud/billing/).

## Connect GitHub

With the Axle Cloud GitHub App installed on the repository, from [Trusted CI](/docs/cloud/trusted-ci/):

- A push to a pipeline's branch, or to its pull request, starts a build.
- The machine clones with a token that reads that one repository and lasts an hour.
- The commit gets a check named Axle that links to the build.

Without it, give the pipeline an address, let the runners clone with their own Git credentials, and start builds by hand.

## Start a build by hand

Open the pipeline and choose Start. It builds the latest commit of the main branch.

## Watch a build

A build waits for a machine, then lists its tasks as a [distributed build](/docs/cloud/builds/) does. Its Machines tab has one log per machine: the checkout, the setup command and what Axle printed. Stop build ends the commands on every machine.
