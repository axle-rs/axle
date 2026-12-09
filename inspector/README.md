# axle-inspector

The browser page `axle run --summarize` writes next to its JSON report: a timeline of the run and the details of every task, such as its status, hash, time saved by the cache and what went into its hash.

It's TypeScript and CSS. `axle-cli`'s build script strips the types from `src/inspector.ts` and `src/app.ts` and embeds them, with `src/page.html` and `src/style.css`, into one self-contained HTML file, together with the report. `src/inspector.ts` holds the logic, tested with Vitest; `src/app.ts` draws the page.

Its colors, fonts and radii come from [`website/src/styles/tokens.css`](../website/src/styles/tokens.css), which `axle-cli` puts before `src/style.css`, so it matches the website and the other pages.

```sh
pnpm --filter axle-inspector typecheck
pnpm --filter axle-inspector test
```
