---
title: Access tokens
description: Create, limit, rotate and revoke the tokens that machines and CI use to reach Axle Cloud.
---

A token is what the Axle CLI and CI use to reach the cache, send run reports and take part in builds. People sign in to the dashboard themselves; tokens are for machines.

## Create a token

Owners and admins create tokens under Access tokens. A token has:

| Setting    | What it does                                                               |
| ---------- | -------------------------------------------------------------------------- |
| Name       | How it shows in lists and in the Activity page                             |
| Access     | Read and write, or Read only, which can fetch entries but never store them |
| Repository | Any repository, or only one, in which case it can report runs for that one |
| Expires    | After 30 days, 90 days or a year, or never                                 |

The secret is shown once, right after the token is made. Copy it then.

On your machine, save it with `axle login`. In CI, set it as a secret named `AXLE_REMOTE_CACHE_TOKEN`.

## Rotate or revoke

Rotating gives a token a new secret under the same name; the old one stops working at once. Revoking ends the token for good. In both cases whatever used the old secret loses the cache until it gets a new one.

A token's name and expiry can be changed later without a new secret.

## Policy

With New tokens must expire on, every new token needs an expiry date. Tokens you already have keep working.

[Alerts](/docs/cloud/alerts/) can tell you when a token expires within seven days, and [Trusted CI](/docs/cloud/trusted-ci/) lets CI in with no token at all.
