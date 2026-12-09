---
title: axle docs
description: Find the pages of Axle's documentation about something, from the terminal or an AI agent.
---

```sh
axle docs remote cache
axle docs remote-cache-unreachable --json
```

`axle docs` finds the pages of this documentation about the words you give it, and prints each page's title, address and description, the sections that mention the words, and the address of the page as Markdown. The index of the pages is built into Axle, so it works offline, needs no repository and matches the version you have.

```text
Remote cache  https://axlers.dev/docs/reference/remote-cache/
  Share task results across machines, teammates and CI, through axle-server, an S3 bucket, an Azure container or a shared folder.
  Where the cache lives: https://axlers.dev/docs/reference/remote-cache/#where-the-cache-lives
  Markdown: https://axlers.dev/docs/reference/remote-cache.md
```

A page ranks higher when the words are in its title, then its headings, its description and its address, then its text. Every word has to appear somewhere on a page for it to be listed, and a word matches the start of a longer one, so `cach` finds `cache`. The code of an error or warning, such as `remote-cache-unreachable`, finds [its page](/docs/messages/). At most eight pages are shown.

Without words, `axle docs` says where the documentation is. When no page matches, it says so and points at the list of every page. Either way it exits with `0`.

## JSON output

`--json` prints the pages as one JSON object, with `formatVersion` first, for other tools and AI agents to read. `pages` is empty when nothing matches.

```json
{
    "formatVersion": 1,
    "query": "remote cache",
    "pages": [
        {
            "title": "Remote cache",
            "description": "Share task results across machines, teammates and CI, through axle-server, an S3 bucket, an Azure container or a shared folder.",
            "url": "https://axlers.dev/docs/reference/remote-cache/",
            "markdown": "https://axlers.dev/docs/reference/remote-cache.md",
            "sections": [
                {
                    "title": "Where the cache lives",
                    "url": "https://axlers.dev/docs/reference/remote-cache/#where-the-cache-lives"
                }
            ]
        }
    ]
}
```

## The documentation as Markdown

Every page of the documentation is also published as Markdown, at its address with `.md` instead of the last `/`: `https://axlers.dev/docs/reference/run/` is `https://axlers.dev/docs/reference/run.md`. Each page's HTML links to it with `<link rel="alternate" type="text/markdown">`. [`https://axlers.dev/sitemap.md`](https://axlers.dev/sitemap.md) lists every page, by section, with its description and the address of its Markdown. Links between pages point at their Markdown too, so an AI agent can follow them without reading HTML.
