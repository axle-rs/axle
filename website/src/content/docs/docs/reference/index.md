---
title: Options overview
description: Every axle command and the options that all of them share, such as the filters, output and cache settings.
---

| Command                                                                             | What it does                                                                             |
| ----------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| [`axle create [<folder>]`](/docs/reference/create/)                                 | creates a new monorepo from a template, asking what it should hold                       |
| [`axle init`](/docs/reference/init/)                                                | adds Axle to a repository                                                                |
| [`axle list`](/docs/reference/list/)                                                | lists the packages in the repository                                                     |
| [`axle list --json`](/docs/reference/list/#json-output)                             | the same list as JSON, for tools and editors                                             |
| [`axle list --tasks`](/docs/reference/list/#choosing-what-to-list)                  | lists every task and its command                                                         |
| [`axle run <task>`](/docs/reference/run/)                                           | runs scripts in every package that has them                                              |
| [`axle exec <command>`](/docs/reference/exec/)                                      | runs any command in each package's folder                                                |
| [`axle run <task> --distributed`](/docs/reference/distributed-builds/)              | starts a build whose tasks other CI jobs run                                             |
| [`axle agent`](/docs/reference/distributed-builds/#running-agents)                  | runs the tasks of a build another CI job started                                         |
| [`axle runner`](/docs/reference/runners/)                                           | builds what a server queues, on this machine                                             |
| [`axle watch <task>`](/docs/reference/watch/)                                       | runs tasks, then runs again what each change affects                                     |
| [`axle graph [<task>]`](/docs/reference/graph/)                                     | shows how packages depend on each other, or the order tasks run in                       |
| [`axle graph --web`](/docs/reference/graph/#in-the-browser)                         | opens the graph as an interactive page in the browser                                    |
| [`axle affected`](/docs/reference/affected/)                                        | lists the packages a change affects                                                      |
| [`axle why affected <package>`](/docs/reference/affected/)                          | explains why a package is affected                                                       |
| [`axle affected --exit-code`](/docs/reference/affected/#deciding-whether-to-deploy) | exits with 1 when a package is affected, so a hosting service can skip a build           |
| [`axle generate [<generator>]`](/docs/reference/generate/)                          | creates a package or files from a generator, or lists the generators                     |
| [`axle generate ci`](/docs/reference/generate/#ci-workflows)                        | writes a CI workflow that runs the tasks each change affects                             |
| [`axle sync`](/docs/reference/sync/)                                                | updates files that follow from the graph, such as TypeScript project references          |
| [`axle boundaries`](/docs/reference/boundaries/)                                    | checks which projects depend on which, and what each file imports                        |
| [`axle release`](/docs/reference/release/)                                          | gives changed packages new versions, changelogs and tags in one commit                   |
| [`axle release add`](/docs/reference/release/#versions-from-change-files)           | writes a change file for the next release                                                |
| [`axle release publish`](/docs/reference/release/#publishing)                       | publishes the released packages and creates their GitHub or GitLab releases              |
| [`axle prune <package>...`](/docs/reference/prune/)                                 | writes a smaller copy of the repository with only those packages, for Docker             |
| [`axle migrate`](/docs/reference/migrate/)                                          | updates `axle.toml`, its presets and plugin settings to this version                     |
| [`axle migrate --upgrade`](/docs/reference/migrate/#upgrading-tools)                | also moves the tools plugins know about to new versions, with the code changes they need |
| [`axle import <repository> <folder>`](/docs/reference/import/)                      | brings another Git repository into a folder, keeping its history                         |
| [`axle show <package>`](/docs/reference/show/)                                      | shows a package's settings and where each came from                                      |
| [`axle why miss <task>`](/docs/reference/cache/#why-a-task-ran)                     | explains why a task ran instead of coming from the cache                                 |
| [`axle cache status`](/docs/reference/cache/#axle-cache-status)                     | shows where the cache is and how big it is                                               |
| [`axle cache clean`](/docs/reference/cache/#axle-cache-clean)                       | removes entries from the local cache, or with `--remote` from the remote cache           |
| [`axle link <url>`](/docs/reference/remote-cache/#connecting-a-repository)          | connects the repository to a remote cache in `axle.toml`                                 |
| [`axle unlink`](/docs/reference/remote-cache/#connecting-a-repository)              | disconnects the repository from its remote cache in `axle.toml`                          |
| [`axle login`](/docs/reference/remote-cache/#logging-in)                            | saves a token for a remote cache server, after checking it                               |
| [`axle logout`](/docs/reference/remote-cache/#logging-in)                           | forgets the token saved for a remote cache server                                        |
| [`axle lsp`](/docs/reference/lsp/)                                                  | the language server for `axle.toml`, which editors start                                 |
| [`axle daemon`](/docs/reference/daemon/)                                            | keeps the repository loaded for an editor, which starts it                               |
| [`axle mcp`](/docs/reference/mcp/)                                                  | the MCP server for AI coding agents, which they start                                    |
| [`axle setup agents`](/docs/reference/mcp/#setting-up-agents)                       | configures AI coding agents to use Axle's MCP server, and tells them how                 |
| [`axle add <plugin>...`](/docs/reference/plugins/#adding-a-plugin)                  | adds plugins to `axle.toml`, downloading each and recording its hash                     |
| [`axle plugins`](/docs/reference/plugins/#finding-plugins)                          | lists the official and community plugins, and the ones in use                            |
| [`axle info`](/docs/reference/info/)                                                | shows Axle's version, the system and the repository's setup, for bug reports             |
| [`axle docs <words>`](/docs/reference/docs/)                                        | finds the pages of the documentation about something, with their Markdown                |
| [`axle completion <shell>`](/docs/reference/completion/)                            | prints the script that completes Axle's commands and options in a shell                  |
| `axle --version`, `axle -V`                                                         | prints the installed Axle version                                                        |
| `axle --help`, `axle -h`                                                            | shows how to use Axle                                                                    |

Settings that come from the environment are listed in [system environment variables](/docs/reference/system-environment-variables/), and what Axle can't find out by itself goes in [axle.toml](/docs/reference/configuration/).

## Exit codes

| Code  | Meaning                                                                                                                                                                                        |
| ----- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `0`   | the command worked                                                                                                                                                                             |
| `1`   | Axle couldn't do it, and printed an error saying what                                                                                                                                          |
| other | `axle run` and `axle exec` exit with the first failing command's exit code, or 130 after Ctrl+C. A failing `before` hook's exit code also ends the run. `axle watch` exits with 0 after Ctrl+C |

Some commands exit with 1 by design, to fail a CI step: [`axle affected --exit-code`](/docs/reference/affected/#deciding-whether-to-deploy) when a package is affected, [`axle boundaries`](/docs/reference/boundaries/) when it finds a problem, and [`axle sync --check`](/docs/reference/sync/) and [`axle migrate --check`](/docs/reference/migrate/) when files are out of date.
