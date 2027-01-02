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

Rules from `axle.toml` don't fail a build when they are broken. To fail it, add `axle boundaries` to the `after` commands of `[ci]`. [Enforced organization rules](#status) do fail it.

## Over time

The chart above the list shows the last 30 days: how many problems and warnings all repositories had together on each day. A repository that wasn't built on a day counts with what its last build found. The button at the right of the filters hides the chart.

## Organization rules

Rules in `axle.toml` belong to one repository. Organization rules are written once, by an owner or admin, and checked against every repository. Open Conformance, then Rules, and choose New rule.

A rule has three parts:

| Part     | What to write                                                                  |
| -------- | ------------------------------------------------------------------------------ |
| Projects | which projects the rule is for: a tag, a project, a repository, or `*` for all |
| Rule     | "May only use" or "May not use"                                                |
| What     | tags, projects, repositories or packages, with commas between                  |

For example:

- `type:app` may only use `type:lib`, `type:util`: an app can't depend on another app, in any repository.
- `*` may not use `acme/payments`: nothing outside that repository reaches into it. Add a second rule for `acme/payments` itself if its own projects may.
- `*` may not use `moment`: no project declares that package.

A rule looks at what a project depends on inside its repository and at the projects it uses from other repositories. "May not use" also looks at the packages it declares from outside. "May only use" leaves those outside packages alone.

Nothing has to change in the repositories: a new rule is checked against what each one last sent, so the results show right away, under the code `organization-rule`. A repository can't turn an organization rule off.

### Status

| Status      | What happens when a project breaks the rule                                |
| ----------- | -------------------------------------------------------------------------- |
| Enforced    | It shows as a problem, and [the build fails](/docs/messages/rules-broken/) |
| Report only | It shows as a warning. Builds go on                                        |
| Off         | Nothing. The rule is kept but not checked                                  |

A new rule starts as Report only, so you can see what it would break before it stops anyone. Enforced rules are checked on builds of pull requests too, which is what lets them block a merge.

To give people time, turn on Change status later and pick a day: the rule reports until then and is enforced from that day on. Any change of status can be set this way.

### Where

A rule covers every repository unless you pick some under Where. Then only projects in those repositories are checked against it.

### How a rule is doing

Each rule on the Rules page shows how many problems it has and in how many repositories. Open it to see the count for each repository; the problems themselves are on the Conformance results, under that repository.

## Owners

An owner is the team behind a set of projects. Owners and admins add them under Conformance, Owners: a name, what it owns and, if you like, the people in it. What it owns is a list of tags, project names or repositories, the same way a rule picks its projects. `*` is everything nobody else owns, so one catch-all owner can sit beside the specific ones.

Each owner shows how many projects it has across the organization. A project's owner is also named in its details on the repository graph, and beside each of its problems on the Conformance results, so the person looking at a problem knows who to ask.

The people in an owner are notified when one of its projects starts having problems in a repository.

## Notifications

Members are notified when a repository starts breaking its rules, and again when it keeps them. Turn these off under Repositories in the notification preferences.

## The repository graph

Repository graph, also in the organization's sidebar, draws the projects of every repository Axle Cloud builds, from the [project graph](/docs/reference/graph/) each build sends. A project sits above what it depends on.

- Choose one repository to see only its projects.
- Search to highlight projects by name.
- Click a project to light up what it uses and what uses it; click it again to see everything.

When a project uses a package that another repository of the organization holds, a dashed line joins the two, so the picture shows how the repositories connect. Axle matches them by name: the package a project declares and the name of the project in the other repository.

### Looking closer

Click a project to open its details: its folder, its tags, what it depends on, what uses it, and the outside packages it declares. From there you can:

- **Focus** on it, which leaves only the projects it needs and the ones that need it, however far away.
- Pick another project under **Path to**, which lights the shortest chain of dependencies between the two.
- **Hide** it. A button above the picture brings hidden projects back.

Group, next to the repository filter, switches between one box for each repository and one for each top folder in it, such as `apps` and `packages`. The download button saves what the picture shows as an SVG file.
