---
title: Getting started with Axle Cloud
description: Create an organization, connect a repository with axle link and axle login, and see its first run.
sidebar:
    label: Getting started
---

## Create an account

Sign up with an email address and a password, or with GitHub, GitLab, Bitbucket or Microsoft. A new email address gets a link to confirm it, which works once and for a day.

The first time you sign in you create an organization and become its owner. An organization has a name and an address, such as `acme`, which is part of every link to it. To join an organization someone else owns, open the invitation they sent you instead.

## Connect a repository

Open Repositories and choose Add repository. The panel shows these steps with your own address filled in.

1. Link the repository. Run this once in the repository and commit the change to `axle.toml`:

    ```sh
    axle link https://cloud.example.com/o/acme --reports
    ```

2. Give Axle a token. Create one in the panel, or under [Access tokens](/docs/cloud/tokens/). On your machine, save it once:

    ```sh
    axle login
    ```

    In CI, set it as a secret named `AXLE_REMOTE_CACHE_TOKEN`.

3. Run a task:

    ```sh
    axle run build
    ```

The repository appears in the dashboard as soon as its first run finishes. `--reports` is what sends the report; it needs Axle 1.1 or newer and writes `reports = true` under `[cache.remote]`.

## Connect with GitHub instead

On the [Trusted CI](/docs/cloud/trusted-ci/) page, Connect GitHub installs the Axle Cloud app on the repositories you pick. Connecting one trusts its CI and opens a pull request that adds `[cache.remote]` to `axle.toml`, so nobody runs `axle link` and CI needs no token.

## Next

- Invite your team under [Members](/docs/cloud/members/).
- Let CI in without a secret with [Trusted CI](/docs/cloud/trusted-ci/).
- Spread a run over several CI jobs with [Builds](/docs/cloud/builds/).
