---
title: Axle Cloud
description: A hosted remote cache, a history of every run and distributed builds for a team, with nothing to run yourself.
---

Axle Cloud is the hosted home for what Axle shares between machines. It keeps your team's [remote cache](/docs/reference/remote-cache/), a report of every run, and hands out the tasks of [distributed builds](/docs/reference/distributed-builds/), so there is no server to run.

```sh
axle link https://cloud.axlers.dev/o/acme --reports
axle login
```

After those two commands every `axle run` reads and writes the shared cache, and its report shows up in the dashboard when it ends.

## What you get

| Page                                            | What it is for                                                                |
| ----------------------------------------------- | ----------------------------------------------------------------------------- |
| [Getting started](/docs/cloud/getting-started/) | Create an organization and connect the first repository                       |
| [Runs and insights](/docs/cloud/runs/)          | Every run with its tasks, logs and timings, and how the cache does over time  |
| [Builds](/docs/cloud/builds/)                   | Distributed builds: start one, watch its logs, stop it or run it again        |
| [Cache](/docs/cloud/cache/)                     | What is stored, how often it is used, and how to clear it                     |
| [Footprints](/docs/cloud/footprints/)           | Hash each task from the files it reads on CI                                  |
| [Access tokens](/docs/cloud/tokens/)            | What machines and CI use to reach the cache                                   |
| [Trusted CI](/docs/cloud/trusted-ci/)           | CI that proves who it is, so no token sits in its secrets                     |
| [Members and roles](/docs/cloud/members/)       | Who can open the organization, and what each person can change                |
| [Single sign-on](/docs/cloud/single-sign-on/)   | Let members in through your own identity provider                             |
| [Alerts](/docs/cloud/alerts/)                   | Tell a chat channel, your own service or an inbox when something needs a look |
| [Billing and usage](/docs/cloud/billing/)       | The plans, what is counted, invoices and a spending limit                     |
| [Your account](/docs/cloud/account/)            | Your profile, how you sign in and where you are signed in                     |

## How it fits with Axle

The CLI stays the same. Axle Cloud answers the same requests as [`axle-server`](/docs/reference/remote-cache/#running-axle-server), so everything the remote cache page says about `axle link`, `axle login`, tokens and `[cache.remote]` holds here too. On top of that it takes [run reports](/docs/reference/remote-cache/#run-reports) and speaks the [distributed builds protocol](/docs/reference/distributed-builds/#the-protocol).

Each organization only ever sees its own entries, runs and builds.
