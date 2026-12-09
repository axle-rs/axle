# Fixtures

Small sample monorepos shared by the tests. Each one has an `expected.json` with the output `axle list --json` must print.

`lockfiles` holds the same small monorepo for pnpm, npm, Yarn 1, Yarn 4 and Bun, before and after a dependency update, with the lockfiles the package managers wrote. Only package `a` gets a newer version of `is-odd`; `b` uses an older `is-odd` through `is-even`, `c` depends on `a`, and the root has its own `is-number`.

`plugins` holds the example plugins the plugin tests start: `services` finds a project in each `services/*/service.json` and adds its tasks, and `crashes`, `hangs`, `nonsense`, `refuses`, `future` and `confused` each fail in their own way. `serve.mjs` answers the plugin protocol for them and counts their starts in `.axle/plugin-starts`. `reports` writes a report and runs hooks, and the rest are written with `@axle-rs/plugin`: `kit` finds services and ships a generator, `batches` runs tasks in batches, and `renames` migrates its settings.

`ci` holds the workflows `axle generate ci` must write for each provider.

`templates` holds three small templates and their `templates.json`, standing in for the `axle-templates` repository in the `axle create` tests: `web` has one app, `empty` only the workspace, and `broken` lists a plugin that doesn't exist.
