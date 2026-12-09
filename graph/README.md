# axle-graph

The browser app behind `axle graph --web` and `axle graph --format html`: an interactive view of the project and task graphs.

It's TypeScript and CSS. `axle-cli`'s build script strips the types from `src/graph.ts` and `src/app.ts` and embeds them, with `src/page.html` and `src/style.css`, into one self-contained HTML file, together with the graph and its layout, which Axle computes. `src/graph.ts` holds the logic, tested with Vitest; `src/app.ts` draws the graph and handles search, focus, zoom and panning.

Its colors, fonts and radii come from [`website/src/styles/tokens.css`](../website/src/styles/tokens.css), which `axle-cli` puts before `src/style.css`, so it matches the website and the other pages.

```sh
pnpm --filter axle-graph typecheck
pnpm --filter axle-graph test
```
