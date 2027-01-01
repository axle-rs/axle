---
title: Trusted CI
description: Let the CI of a repository use Axle Cloud without a token, by trusting the identity GitHub Actions, GitLab CI or Bitbucket Pipelines gives its jobs.
---

A trusted repository's CI proves who it is, so no token sits in its secrets. Axle exchanges the identity token the CI service gives each job for access to the cache.

## Trust a repository

An owner or admin does this once per repository, under Trusted CI:

1. Link the repository with the organization's address, which names the organization:

    ```sh
    axle link https://cloud.example.com/o/acme --reports
    ```

2. Give the CI job its identity, as shown below.
3. Choose Trust repository and give the repository's name and its main branch.

## What the job needs

GitHub Actions:

```yaml
permissions:
    id-token: write
    contents: read
```

GitLab CI, with the organization's address as the audience:

```yaml
id_tokens:
    AXLE_REMOTE_CACHE_ID_TOKEN:
        aud: https://cloud.example.com/o/acme
```

Bitbucket Pipelines:

```yaml
- step:
      oidc:
          audiences:
              - https://cloud.example.com/o/acme
      script:
          - export AXLE_REMOTE_CACHE_ID_TOKEN=$BITBUCKET_STEP_OIDC_TOKEN
          - axle run build
```

A GitLab that isn't gitlab.com is trusted by its address, which you give with the repository; Axle Cloud has to be able to reach it. A Bitbucket repository is named `workspace/uuid`, with the UUID from its Pipelines settings. Azure Pipelines has no identity of this kind, so it keeps using a [token](/docs/cloud/tokens/).

## Main branch

A run on the repository's main branch uses the organization's shared cache. Any other branch or pull request reads it and writes to an area of its own. See [Cache](/docs/cloud/cache/).

## Connect GitHub

Connect GitHub installs the Axle Cloud app on the repositories you choose. Connecting one trusts its CI, with its default branch as the main one, and opens a pull request that adds `[cache.remote]` with `reports = true` to `axle.toml`. A repository whose `axle.toml` already names a remote cache is trusted without a pull request. The workflow still needs `permissions: id-token: write`, which the pull request says.

## Stop trusting

Stop trusting ends it at once: the repository's CI can't reach the cache until it gets a token or is trusted again.
