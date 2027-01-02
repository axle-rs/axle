---
title: Conformance
description: See which repositories of an organization break their boundaries rules, hear when one starts to, and see their projects in one picture.
---

Conformance shows, for every repository Axle Cloud builds, whether it keeps the rules in its `axle.toml`. It comes with the Enterprise plan.

## What is checked

Each [CI build](/docs/cloud/ci/) runs [`axle boundaries`](/docs/reference/boundaries/) after its `setup` command and sends what it found. That covers:

- the [rules](/docs/reference/boundaries/#rules) about which projects may depend on which;
- [imports](/docs/reference/boundaries/#imports) of packages a project doesn't declare, and imports that reach into another package's folder;
- the [rules plugins add](/docs/reference/boundaries/#rules-from-plugins), such as every package having a README.

Nothing is set up in the dashboard: write the rules in `axle.toml` and they are checked on the next build. Builds of pull requests aren't counted, so the page shows each repository as its branches stand.

## Read the page

Open Conformance in the organization's sidebar. Each repository shows the branch of its latest checked build, how many projects and dependencies were checked, and one of:

| Result          | What it means                                               |
| --------------- | ----------------------------------------------------------- |
| No problems     | Every rule is kept.                                         |
| Problems        | At least one rule is broken. Open the row to read each one. |
| Warnings        | Only rules a plugin marks as warnings are broken.           |
| Not checked yet | CI is on, and the repository hasn't had a build since.      |

A problem shows its code, the file and line, what is wrong and how to fix it, as `axle boundaries` prints it.

Broken rules don't fail a build. To fail it, add `axle boundaries` to the `after` commands of `[ci]`.

## Notifications

Members are notified when a repository starts breaking its rules, and again when it keeps them. Turn these off under Repositories in the notification preferences.

## The repository graph

Repository graph, also in the organization's sidebar, draws the projects of every repository Axle Cloud builds, from the [project graph](/docs/reference/graph/) each build sends. A project sits above what it depends on.

- Choose one repository to see only its projects.
- Search to highlight projects by name.
- Click a project to light up what it uses and what uses it; click it again to see everything.

When a project uses a package that another repository of the organization holds, a dashed line joins the two, so the picture shows how the repositories connect. Axle matches them by name: the package a project declares and the name of the project in the other repository.
