---
title: Introduction
description: What Axle is, what it does today and where to start.
---

Axle is the build tool for monorepos, written in Rust. It finds the packages in your repository, works out the order their scripts must run in, and runs them in parallel.

## Why Axle

Axle is built around a few promises:

- It is fast, and each speed target is tested.
- It is one small binary that reads the files you already have.
- A cached result will never differ from running the task.
- Errors tell you how to fix them, and each has [its own page](/docs/messages/).
- pnpm, npm, Yarn, Bun, nub and aube all work the same, on Windows, macOS and Linux.
- Plugins can be written in any language.
- The remote cache server is free to host yourself.
- Axle collects no data.

## What works today

Axle discovers JavaScript and TypeScript repositories managed with pnpm, npm, Yarn, Bun, nub or aube, and [`axle.toml`](/docs/reference/configuration/) adds projects in any other language. With it you can:

- list packages and tasks with [`axle list`](/docs/reference/list/), and run them in order and in parallel with [`axle run`](/docs/reference/run/), in an [interactive view](/docs/reference/run/#terminal-ui), or only in the packages a change [affects](/docs/reference/affected/);
- skip every task whose inputs haven't changed with the [local cache](/docs/reference/cache/), and share results with your team and CI through a [remote cache](/docs/reference/remote-cache/) you host yourself;
- set a repository up with [`axle init`](/docs/reference/init/), and re-run what each change affects with [`axle watch`](/docs/reference/watch/);
- see every task, run it and check `axle.toml` as you type in [VS Code and JetBrains IDEs](/docs/getting-started/editor-integration/);
- teach Axle about other ecosystems with [plugins](/docs/reference/plugins/), such as the official ones for [Python](/docs/official-plugins/python/), [Rust](/docs/official-plugins/cargo/), [Go](/docs/official-plugins/go/), [.NET](/docs/official-plugins/dotnet/), [Gradle](/docs/official-plugins/gradle/) and [Maven](/docs/official-plugins/maven/);
- explore the graph in the browser with [`axle graph`](/docs/reference/graph/), and let [AI coding agents](/docs/getting-started/ai-agents/) use Axle through its MCP server;
- grow the repository with [`axle generate`](/docs/reference/generate/), [`axle sync`](/docs/reference/sync/), [`axle migrate`](/docs/reference/migrate/) and [`axle import`](/docs/reference/import/), and keep its structure healthy with [`axle boundaries`](/docs/reference/boundaries/);
- version, changelog and publish packages with [`axle release`](/docs/reference/release/), and build Docker images and skip deploys with [`axle prune`](/docs/reference/prune/) and [`axle affected --exit-code`](/docs/reference/affected/#deciding-whether-to-deploy).

## Where to go next

- [Install Axle](/docs/getting-started/installation/), or [add it to a monorepo you already have](/docs/getting-started/add-to-existing-repository/).
- Learn how Axle sees [packages and their dependencies](/docs/core-concepts/packages-and-dependencies/).
- Check how to [structure a repository](/docs/crafting-your-repository/structuring-a-repository/) so Axle finds everything.
- Look up a [command](/docs/reference/), or what a [message](/docs/messages/) means.
