---
title: This build breaks an enforced rule
description: 'What "this build breaks 1 of the organization''s enforced rule" means in a build''s log and how to fix it.'
sidebar:
    order: 155
---

```text
web uses react, which the rule "No React" doesn't allow
error: this build breaks 1 of the organization's enforced rule
hint: Fix what is listed above, or ask an owner of the organization to change the rule.
```

## Why it happens

After the setup command, [`axle runner`](/docs/reference/runners/#surveying) tells the server which projects the repository holds and what each one uses. The server checked that against the rules its organization enforces, found the ones listed above the error, and answered that the build must fail. The job ends there, before its tasks run.

On Axle Cloud these are the [organization rules](/docs/cloud/conformance/#organization-rules) whose status is Enforced. They aren't in the repository's `axle.toml`, so the repository can't turn them off.

## How to fix it

Each line above the error names a project, what it uses and the rule that forbids it. Remove that dependency, or move the code so the project no longer needs it, then push again.

If the rule is wrong for this repository, an owner or admin of the organization can change it, set it to report only, or leave this repository out of it.
