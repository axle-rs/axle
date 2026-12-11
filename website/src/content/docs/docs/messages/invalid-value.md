---
title: "An option has a value it can't use"
description: 'What "an option has a value it can''t use" means and how to fix it.'
sidebar:
    order: 20
---

```text
error: 'x' isn't a value for --concurrency
hint: Use a number such as 4, or a share such as 50%.
```

## Why it happens

The value after an option isn't one it accepts. If the value is missing altogether, the message is `--filter needs a value`, with that option's name.

The same happens when an `AXLE_*` variable, such as `AXLE_CONCURRENCY`, `AXLE_CACHE` or `AXLE_CACHE_MAX_SIZE`, holds a value its setting doesn't accept:

```text
error: 'x' in AXLE_CACHE isn't a value for --cache
hint: Use local: and remote: with rw, r, w or off, such as local:rw,remote:r, or none.
```

The code also covers a remote cache address Axle can't use, such as an `s3://` address without a bucket or a scheme it doesn't know, a team name with characters it doesn't take, and, for `axle login`, an empty token or an address that isn't a server's. For [`axle release`](/docs/reference/release/), it covers a `--group` that isn't one of the `[[release.groups]]` in `axle.toml`, and a `--pre` name npm can't use as a tag, such as `latest`, `1` or `v2`. For `axle add`, it covers `--name` given with more than one plugin.

## How to fix it

Use one of the values in the hint; see [axle run](/docs/reference/run/), [axle cache](/docs/reference/cache/), the [remote cache](/docs/reference/remote-cache/) and [system environment variables](/docs/reference/system-environment-variables/).
