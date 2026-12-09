# axle-imports

Finds the imports of JavaScript and TypeScript files, so Axle can tell which packages depend on which from the source.

`specifiers` reads one file's `import`, `export … from`, dynamic `import()` and `require` calls with a small tokenizer that skips comments, strings, template literals and regular expressions. `imports` does it for every `.js`, `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.mts` and `.cts` file Git doesn't ignore, in parallel, and keeps the results in `.axle/imports.json` by each file's size and modification time, so a file that hasn't changed isn't read again.

The engine turns the imports into dependencies when `scanImports` is on, `axle boundaries` reads the same results, and so does test impact, to find the test files a change reaches. See [docs/design/08-plugins.md](../../docs/design/08-plugins.md), [docs/design/13-boundaries.md](../../docs/design/13-boundaries.md) and [docs/design/20-test-impact.md](../../docs/design/20-test-impact.md).
