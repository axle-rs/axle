# Design: plugins for JavaScript tools and Docker

A repository of Vite apps tested with Vitest, linted with ESLint and shipped in Docker images already says what its tasks are, in each tool's config file. Official plugins, written in TypeScript with `@axle-rs/plugin`, read those files and add the tasks, with the outputs and settings that make caching right, so the repository doesn't write a script or a line of `axle.toml` for each package.

## What the user sees

```toml
[plugins.vite]
source = "npm:@axle-rs/plugin-vite@1.0.0"
hash = "sha256-…"

[plugins.docker]
source = "npm:@axle-rs/plugin-docker@1.0.0"
hash = "sha256-…"
archive = "dist/{name}.tar"
```

| Plugin       | Finds                                                                   | Adds                                                                                                                                                   |
| ------------ | ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| vite         | `vite.config.*`, except SvelteKit and React Router apps                 | `build` with the output folder as outputs, persistent `dev` and `preview`                                                                              |
| vitest       | `vitest.config.*`, or a `vite.config.*` with a `test` section           | `test`, `vitest run`, with `coverage/**` as outputs                                                                                                    |
| jest         | `jest.config.*`, or `jest` in `package.json`                            | `test`, `jest`, with `coverage/**` as outputs                                                                                                          |
| playwright   | `playwright.config.*`                                                   | `e2e`, `playwright test`, not cached, with the report and results folders as outputs                                                                   |
| eslint       | `eslint.config.*`                                                       | `lint`, `eslint .`, reading the root config too and writing nothing                                                                                    |
| oxlint       | `.oxlintrc.json`, `oxlint.config.*`                                     | `lint`, `oxlint`, reading the root config too and writing nothing                                                                                      |
| biome        | `biome.json`, `biome.jsonc`                                             | `lint` and `check`, reading the root config too and writing nothing                                                                                    |
| prettier     | a Prettier config in the package or at the root                         | `format`, not cached, and `format:check`, reading the root config too and writing nothing                                                              |
| stylelint    | `.stylelintrc*`, `stylelint.config.*`, or `stylelint` in `package.json` | `lint:css`, `stylelint "**/*.css"`, writing nothing                                                                                                    |
| typescript   | `tsconfig.json`                                                         | `typecheck`, `tsc --noEmit`, reading the root tsconfigs too and writing nothing; `build` with the `outDir` as outputs when the build script runs `tsc` |
| next         | `next.config.*`                                                         | `build` with the build folder but not its cache as outputs, persistent `dev` and `start`; `upgrade` to Next.js 16                                      |
| nuxt         | `nuxt.config.*`                                                         | `build` with `.output` and `.nuxt` as outputs, persistent `dev` and `preview`                                                                          |
| sveltekit    | `svelte.config.*` with `@sveltejs/kit` as a dependency                  | `build` with `.svelte-kit/output` and `build` as outputs, persistent `dev` and `preview`, `typecheck`                                                  |
| astro        | `astro.config.*`                                                        | `build` with the `outDir` as outputs, persistent `dev` and `preview`, `check`                                                                          |
| react-router | `react-router.config.*`                                                 | `build` with `build` as outputs, persistent `dev` and `start`, `typecheck`                                                                             |
| nestjs       | `nest-cli.json`                                                         | `build` with `dist` as outputs, persistent `dev` and `start`                                                                                           |
| angular      | `angular.json`                                                          | `build` with each project's output folder as outputs, persistent `dev`, `test` when a project has a test target                                        |
| storybook    | `.storybook/main.*`                                                     | `build-storybook` with `storybook-static` as outputs, persistent `storybook`                                                                           |
| cypress      | `cypress.config.*`                                                      | `e2e` and `component` for the sections the config has, not cached                                                                                      |
| react-native | `expo` or `react-native` in `package.json`                              | persistent `dev`, ready on port 8081, and Expo's `export` with `dist` as outputs                                                                       |
| webpack      | `webpack.config.*`                                                      | `build` with the output folder as outputs, persistent `dev` with a `devServer`                                                                         |
| rspack       | `rspack.config.*`                                                       | `build` with the output folder as outputs, persistent `dev` with a `devServer`                                                                         |
| rsbuild      | `rsbuild.config.*`                                                      | `build` with the output folder as outputs, persistent `dev` and `preview`                                                                              |
| rollup       | `rollup.config.*`                                                       | `build` with the output folder or file as outputs                                                                                                      |
| esbuild      | `esbuild.config.*`, or a `build` script that runs `esbuild`             | `build` with the `outdir` or `outfile` as outputs                                                                                                      |
| tsdown       | `tsdown.config.*` or `tsup.config.*`                                    | `build` with the `outDir` as outputs                                                                                                                   |
| prisma       | a Prisma schema                                                         | `generate`, with each generator's `output` as outputs                                                                                                  |
| docker       | `Dockerfile`, `<name>.Dockerfile`, `Dockerfile.<name>`, `Containerfile` | `docker-build`, after the package's `build`, not cached unless written to an archive                                                                   |

`axle list` shows the tasks, and `axle show` says they came from the plugin. Each plugin's settings name its tasks, or turn one off with `false`; Playwright's `cache` caches its tests, and Docker's `tags` and `archive` say how images are tagged and where one is written. Each plugin has its page under Official plugins.

## Running the tool

Axle runs a task's `command` through the shell, without `node_modules/.bin` on the `PATH`, so the JavaScript plugins run each tool through the repository's package manager: `pnpm exec`, `npx --no --`, `yarn` or `bunx`, read from the root `package.json` and lockfiles the way Axle reads it. That runs the version the package installs, and fails rather than downloads one when it isn't installed. With npm, the `--` stops npm from taking the options right after the tool, such as `tsc --noEmit`, as its own. An esbuild config is a script rather than a tool's config, so it runs with `node` itself, or `yarn node` for Plug'n'Play: `npx --no -- node` would look for a package named `node`.

## Scripts the repository already has

A plugin's `command` replaces a package's script of the same name, so a plugin that added `build` to every package with a Vite config would silently replace `"build": "tsc && vite build"`. The plugins leave a task out when the package has a script of that name that runs anything else. When the script runs exactly what the plugin would, such as `vite build`, the plugin's task replaces it: the command is the same, and the task gains its outputs and settings.

## Reading configs

The configs are TypeScript or JavaScript, and running them would mean loading the tool and its plugins inside Axle's plugin, with whatever side effects they have. The plugins read the few options they need, Vite's `outDir` and `root` and Playwright's `outputDir` and `outputFolder`, as plain strings from the text instead. An option set to anything else, or set to different strings in two places, can't be read, and the plugin leaves `outputs` out, so Axle finds the files the task writes itself.

## Code

- **`npm/plugin`:** `@axle-rs/plugin/javascript`, the helpers the JavaScript plugins share and other plugins can use: `packageManager`, `exec`, `packageJson`, `findConfig`, `readOption`, `outputGlob`, `outputsFrom`, `taskName` and `toolTask`.
- **`plugins/<name>`:** each plugin, laid out like the template `create-axle-plugin` writes, bundled with esbuild into `dist/plugin.js`, with workspace and catalog dependencies and no workflows of its own.
- **`plugins/testing.mts`:** what their end-to-end tests share.

## Tests

- **Unit:** each plugin answers `tasks` for sample repositories through `start` from the kit: the files it finds, the outputs it reads, the scripts it keeps, and its settings, wrong ones included.
- **End to end:** each plugin is bundled and listed in a sample npm workspace with a stand-in for its tool, installed offline, and the real `axle` runs its tasks: passed, then from the cache, then again after a change. Docker's runs a stand-in `docker` from the `PATH`.

## Decisions

1. **The tools run through the package manager, not by a path into `node_modules`.** A path would change with how the package manager lays out `node_modules`, wouldn't exist under Yarn's Plug'n'Play, and would need the plugin to look before installing. The package manager knows where its binaries are on every system.
2. **A script that runs something else wins; one that runs the same command is taken over.** The plugin layer is the weakest, but a plugin's command still replaces a script, so the plugin has to step aside itself. Taking over an identical script is what makes the plugin useful in a repository whose packages already have `"build": "vite build"`, and it changes nothing about what runs.
3. **Options are read from the text, never by running the config,** and an option that can't be read leaves `outputs` to Axle instead of guessing `dist`. A wrong `outputs` would cache the wrong files; Axle finding the outputs itself is always right, only stricter about running two tasks of a package at once.
4. **Vite's `dev` and `preview` are ready by the log line with the `Local` address,** not by a URL, since Vite moves to the next port when its own is taken and a URL check could find another server.
5. **No batch mode for Vitest.** Running many packages in one Vitest process with `projects` shares one Vitest version, one working folder and one environment between packages, and needs every line of output told apart by package. That isn't the same as running each package alone, which caching assumes, and Axle already runs packages side by side.
6. **Playwright isn't cached by default.** End-to-end tests depend on servers, browsers and the network, which no hash covers; `cache = true` is there for tests that don't.
7. **Docker images aren't cached unless written to an archive.** A cache hit restores files, and an image lives in Docker, so a cached result would claim an image that isn't there. With `archive`, the image is a file, `docker load` brings it back, and caching is honest.
8. **Docker's task waits for `build` always,** rather than only when the plugin can see a `build` script, since `build` may come from `axle.toml` or another plugin such as Vite's. The cost is an error in a repository with no `build` at all, which `dependsOn = []` in `axle.toml` fixes.
9. **The build context is the Dockerfile's folder,** so the task's inputs are the package's files. A build from the repository root needs its own task, or `axle prune --docker`.
10. **A shared helper module in the kit, not a package of its own.** The plugins need the same few functions, and community plugins for other JavaScript tools need them too.
