---
title: CI
description: Have Axle Cloud build a repository on every push, on your own machines or on its own, from a [ci] section in axle.toml.
---

With CI on, Axle Cloud builds a repository itself. A push queues a build, a machine checks the code out and runs it, and the result shows on the repository's page and on the commit. What a build runs is written in the repository, so it's reviewed and versioned like the rest of the code.

## Say what a build runs

Add a `[ci]` section to the root `axle.toml` and commit it:

```toml
[ci]
setup = "pnpm install --frozen-lockfile"
tasks = ["build", "test"]
after = ["./scripts/publish-preview.sh"]
machines = 3
branches = ["main", "release/*"]
pullRequests = true
```

Only `tasks` is required. `setup` and `after` are plain commands, so a build can run anything, not only Axle tasks. [The `[ci]` reference](/docs/reference/configuration/#ci) explains each setting.

## Turn CI on

Open Repositories and choose Set up CI, or open a repository's Settings. Owners and admins can.

| Setting                        | What it means                                                                       |
| ------------------------------ | ----------------------------------------------------------------------------------- |
| Repository                     | Its name, as `owner/name`.                                                          |
| Address                        | Where to clone it from. Leave it empty when [GitHub is connected](#connect-github). |
| Build on Axle Cloud's machines | Off, a build waits for [machines of your own](#build-on-your-machines).             |

The Settings page also shows the `[ci]` section as the latest build read it. To change what a build runs, change the file.

## Build on your machines

Give a machine Git, Axle, whatever the repository needs to build, and a [token](/docs/cloud/tokens/) that may write:

```sh
AXLE_REMOTE_CACHE_TOKEN=<token> axle runner --url https://cloud.axlers.dev/o/<organization>
```

It builds one job at a time until it's stopped, each in a fresh folder that it deletes afterwards. A build with `machines = 3` needs three machines free to go at full speed, and still finishes with one. The Machines page lists each one, what it's building and when it was last seen. [`axle runner`](/docs/reference/runners/) has its options.

## Build on Axle Cloud's machines

Where Axle Cloud has machines of its own, a repository's settings have a switch for them. Each build then gets fresh machines that are thrown away when it ends, and their time counts as [machine minutes](/docs/cloud/billing/). `size` in `[ci]` picks how large they are, and [a pool](/docs/reference/configuration/#ci) adds machines of another size for the tasks that need them.

## Connect GitHub

With the Axle Cloud GitHub App installed on the repository, from [Trusted CI](/docs/cloud/trusted-ci/):

- A push, or a commit on a pull request, starts a build when `[ci]` covers its branch. Pull requests from forks are never built.
- The machine clones with a token that reads that one repository and lasts an hour.
- The commit gets a check named Axle that links to the build.

Without it, give the repository an address, let the machines clone with their own Git credentials, and start builds by hand.

## Start a build by hand

Open the repository and choose Start a build. It builds the latest commit of the branch you name, whatever `branches` says.

## Build on a schedule

A workflow builds a repository without a push. Open Workflows in the organization's sidebar and choose New workflow. Owners and admins can.

| Setting    | What it means                                                    |
| ---------- | ---------------------------------------------------------------- |
| Name       | What the workflow is called.                                     |
| Repository | One with CI on.                                                  |
| Branch     | The branch to build. Leave it empty for the default branch.      |
| Runs       | Every hour, every day, every week, or only when started by hand. |
| Day, Time  | The day of the week and the hour it runs at, in UTC.             |

The build runs what the `[ci]` section says, and builds its branch even when `branches` leaves it out. Each workflow shows its latest build and when it runs next. Any member can start one with Run now; pausing one keeps it from starting on its own.

## Follow a build

A build's Summary tells what happened step by step: which machine took it, the checkout, the setup command, the tasks with how many came from the cache, each `after` command, and how long every step took. Tasks, Graph and Timeline show the tasks as a [distributed build](/docs/cloud/builds/) does. Logs has what each machine printed. Stop build ends the commands on every machine.
