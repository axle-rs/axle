# Changelog

This file lists what changed in each version of Axle, newest first, in the sections `axle release` writes: breaking changes, features, fixes and other changes. Versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html). The [documentation](https://axlers.dev/docs/) describes each feature in full.

## 1.1.0

### Features

- **`axle add`:** takes several plugins at once, such as `axle add rsbuild rspack webpack`.
- **Plugin settings:** a plugin lists its settings in `axle-plugin.toml` with `settings = [...]`, and Axle warns with [`unknown-plugin-setting`](https://axlers.dev/docs/messages/unknown-plugin-setting/) about any other key in its table, such as `lnit` for `lint`, instead of ignoring it without a word. Every official plugin lists its settings.
- **Generators:** a script generator can return `{ update: "..." }` for a file that's already there, to change it; plain text still never overwrites a file, and `--dry-run` shows the change as a diff.
- **Azure Pipelines:** run reports and distributed builds take the repository, branch, commit and pull request from Azure Pipelines' variables, and a repository on Azure Repos is named `project/repository`.
- **Run reports:** with `reports = true` under `[cache.remote]`, or `axle link <url> --reports`, Axle sends a report of each run to the server once it ends, for a server that keeps the history of runs. The request is part of the [remote cache's HTTP API](https://axlers.dev/docs/reference/remote-cache/#run-reports), and a report that can't be sent is the warning [`run-report-not-sent`](https://axlers.dev/docs/messages/run-report-not-sent/).
- **Task logs:** `logs = true` under `[cache.remote]` adds each task's output to the run's report, for a server that shows task logs. It is off by default, because output can hold secrets.
- **Run report links:** when the server that keeps run reports answers with a link, Axle prints it after the run, and on GitHub Actions it adds the server's summary to the job's summary.
- **Distributed builds:** `axle run --distributed` starts a build on a server that hands out tasks, and `axle agent` in other CI jobs runs them one at a time, each going to whichever job is free. The job that started it prints every task's output and exits with the run's result. `--split <count>` cuts a task with `split = true` into pieces, so several agents share its test files. The [protocol](https://axlers.dev/docs/reference/distributed-builds/#the-protocol) is public, for any server to implement.
- **Runners:** `axle runner` turns a machine into one that builds what a server queues. It takes a job, checks the code out, and runs what the new `[ci]` section of `axle.toml` says: a setup command, the tasks spread over the build's machines, and any commands after them. It sends back what was printed, how much of the machine's processor and memory the job used, and what `axle boundaries` found along with the project graph. A server that enforces rules of its own can fail the job after setup. The protocol is public, so any server can hand out jobs.
- **`[ci]`:** `prepare` runs commands side by side before `setup`, `env` sets variables for the whole build, `silence` stops a build that prints nothing for too long, and `size` and `image` say what machine a server should start. `[ci.pools.<name>]` adds machines of another size or image to a build, and can keep them to the tasks it names. `axle agent --only <task>` does the same for an agent started by hand. A runner whose job comes with a token of its own uses it for the cache, so a server can keep a pull request's results apart from the main branch's. A job's commands get the repository's name from the server in `AXLE_REPOSITORY`, so reports and footprints land on the right repository whatever address it was cloned from.
- **Footprints:** in CI on Linux, Axle asks the remote cache's server for each task's footprint, the files it read on earlier runs, and hashes the task from those instead of from everything it declares. It follows the tasks that run and sends what they read when the run ends. A server that doesn't keep footprints changes nothing. The requests are part of the [remote cache's reference](https://axlers.dev/docs/reference/remote-cache/#footprints).
- **Graph:** `axle graph --format json` lists each project's `tags` and `uses`, the packages it declares that aren't in the repository.
- **CI without a stored token:** with no token set, Axle exchanges the CI's identity token for a short-lived one at the server, for a server that trusts the repository. GitHub Actions needs `id-token: write`; other CIs set `AXLE_REMOTE_CACHE_ID_TOKEN`. The request is part of the [remote cache's HTTP API](https://axlers.dev/docs/reference/remote-cache/#ci-without-a-stored-token).

### Fixes

- **tsdown plugin:** a library's `dev` script of `tsdown --watch` or `tsup --watch` becomes the plugin's `dev` task, which is ready once the first build finishes, so `axle run dev` and the tasks that wait for it know when the library is built.
- **Cargo generators:** `cargo:app` and `cargo:library` write the crate's `Cargo.lock` outside a Cargo workspace, so its first build doesn't leave a new file for Git.
- **READMEs:** `axle generate package`, the `cargo`, `go`, `dotnet` and `maven` generators and the config packages of `axle create` and the templates write a `README.md`, as the Python and Gradle generators already did, so the conformance `readme` rule passes in a repository made with them.
- **CI workflows:** `axle generate ci` sets up Rust, Go, .NET, uv and a JDK with Maven or Gradle when the repository uses the `cargo`, `go`, `dotnet`, `python`, `maven` or `gradle` plugin, so their tasks also run on GitLab and Bitbucket, whose `node:lts` image has none of them. It installs .NET 11, which `dotnet:app` and `dotnet:library` target, and runs `typecheck` beside `build`, `test` and `lint` when a project has it.
- **Cypress plugin:** `e2e:open`, which runs `cypress open`, is an interactive task that gets the terminal and is never cached, named by the new `open` setting.
- **Plugins added after `axle generate`:** a tool a package only has for a bundler adapter, such as `esbuild` beside `rollup-plugin-esbuild` or `esbuild-loader`, doesn't bring in that tool's plugin, which would give the package no tasks.
- **Rspack and webpack plugins:** an `output.path` set with `path.resolve(__dirname, 'out')` or `resolve(import.meta.dirname, 'out')` is read, so the build's outputs are declared instead of found after the run.
- **Expo apps:** `axle create` and `axle generate` keep `expo-env.d.ts` in the app's own `.gitignore`, where Expo looks for it, so the first `expo start` doesn't write a new one.
- **Oxlint and ESLint plugins and their `setup` generators:** in a package whose `lint` runs another linter, Oxlint runs as `lint:oxlint` and ESLint as `lint:eslint`, and `oxlint:setup` and `eslint:setup` add that script, instead of the second linter never running there.
- **Dependency versions from generators:** a package a generator adds to a `package.json` that the repository already uses, such as TypeScript, gets the range the repository uses, instead of the generator's own.
- **`axle generate --no-install` with pnpm:** the next steps say to run `pnpm approve-builds` if `pnpm install` stops at build scripts it hasn't been told about.
- **`axle generate` adding a plugin:** when the generator then stops, such as `cypress:setup` in a package that has Playwright, `axle.toml` is put back as it was. `playwright:setup` starts the app with the repository's package manager, such as `pnpm run dev`, instead of `npm run dev`.
- **`storybook:story`:** when the component isn't there yet, it also writes a starter one, so `build-storybook` doesn't fail on the import.
- **`nuxt:server-route`:** a route such as `users` goes in `server/api`; one that starts with `routes/` goes in `server/routes`.
- **Conformance plugin:** the `readme` rule names the package's folder, such as `packages/ui: has no README`, like the other rules name their file.
- **Generator values:** a value that doesn't match a variable's `pattern` gets the variable's help with the error, so `go:library` says that a Go package name has no `-` or `_`.
- **Run header:** `axle run` and `axle exec` name the package manager only when a task runs through it, not for Rust, Go, Python or other commands that run directly.
- **Stopping with Ctrl+C:** a task that exits cleanly when stopped, as most dev servers do, counts as stopped in the summary instead of passed.
- **Failed tasks in strict mode:** the hint names the left-out environment variables only when the task's output mentions them, instead of counting every left-out variable after any failure.
- **`install-failed`:** when the package manager isn't installed, the warning says the install didn't run and the hint says to install it, instead of pointing at output that was never printed.
- **Shared config packages:** an app that keeps its own config, such as the Angular and NestJS templates' `.prettierrc`, no longer gets the shared config package it doesn't use in its `devDependencies`.
- **`task-from-two-plugins`:** the hint names the task and the table to rename it in, such as `build = "build:rolldown"` under `[plugins.rolldown]`.
- **`prisma:setup`:** the script that runs `prisma generate` is named `generate`, so the Prisma plugin takes it over with its cached outputs, instead of the package having both `db:generate` and `generate`.
- **Stopping on Windows:** after Ctrl+C, a task run through a batch file, such as `pnpm.cmd` or `vite.cmd`, ends as soon as cmd asks `Terminate batch job (Y/N)?`, instead of after about 13 seconds, and the question isn't printed.
- **Prettier in SvelteKit and Astro apps:** `axle create` and `axle generate` give their `prettier.config.mjs` `prettier-plugin-svelte` or `prettier-plugin-astro`, so `format` formats `.svelte` and `.astro` files instead of skipping them.
- **`axle create` with Yarn:** the `.gitignore` leaves out `.yarn/`, keeping only the folders Yarn says to commit, so `.yarn/install-state.gz` isn't committed.
- **Templates:**
    - the ESLint config package depends on `oxlint`, which `eslint-plugin-oxlint` needs, so Yarn doesn't warn on install;
    - the NestJS and Expo templates' root `dev` runs the persistent `dev` task, instead of `start:dev` or a `start` script that isn't there;
    - the Next.js and Express template's API listens on 3001, so it doesn't race the Next.js app for 3000;
    - the React Router template drops create-react-router's Dockerfile, which needed a `package-lock.json` and left out the workspace's packages; its README points at `docker:dockerfile` instead;
    - the library template's `typecheck` checks `tests` too;
    - the Vue app's `build` only builds, leaving types to `typecheck`, and its ESLint config takes the shared JavaScript rules without applying the TypeScript and Oxlint ones twice;
    - every template ignores `*.log` and `.DS_Store`;
    - the React apps get a Vitest test and `test` and `typecheck` scripts, with `build` leaving types to `typecheck`, like the Vue app;
    - in the React + Express template, the web app shows a message from the API's new `/api/hello` route, and Axle's dev proxy serves both apps on http://localhost:8080.
- **CI workflows:** the GitHub and Bitbucket workflows run on pushes to the branch the repository is on, or Git's `init.defaultBranch`, instead of always `main`, so a repository on `master`, as Git for Windows makes them, runs CI on push.
- **`axle generate package`:** a TypeScript package builds with a `tsconfig.build.json` that leaves `*.test.*` and `*.spec.*` files out, so the tests that `vitest:test` and `jest:test` write in `src` aren't compiled into `dist`; `typecheck` still checks them. The TypeScript plugin takes over `tsc -p tsconfig.build.json` as a `build` script, and finds `references` in a `tsconfig.json` written with a space before the colon.
- **Installing after `axle generate`:** with pnpm, the build scripts of Cypress and Detox are allowed and run, since `cypress:setup`'s tests can't start without the Cypress app its script downloads; the others are still left off. The JSON report lists them under `built`.
- **Stylelint plugin and `stylelint:setup`:** `lint:css` runs with `--allow-empty-input`, so it passes in a package with no CSS yet instead of failing with `NoFilesFoundError`. The script without it is still taken over. The config `stylelint:setup` writes leaves out the folders builds write, such as `storybook-static` and `.next`, not only `dist`.
- **`docker:dockerfile`:** a package without a `start` script, such as a Vite app, gets an image that serves its built files with nginx instead of one that fails to start, and a Node.js image sets `PORT` to the 3000 it exposes.
- **`angular:app` and `nestjs:app`:** a new app gets the first port from 4200, or 3000 for Nest, that no other such app in the repository uses, so `axle run dev` doesn't stop with "Port 4200 is already in use".
- **Storybook plugin:** the script `storybook dev -p 6006`, which `storybook init` and `storybook:setup` write, is taken over, so `storybook` runs as a persistent task with its ready check instead of an ordinary cached one. It keeps the script's port, and is ready when Storybook prints its `Local:` address, which Storybook 11 prints where it used to say it started.
- **`axle generate move`:** the `path` dependencies in `Cargo.toml` and the local paths in `go.mod` and `go.work` follow the package, so Rust and Go projects that depend on it still build.
- **Cache:** a `node_modules` folder inside a task's declared outputs, such as the server dependencies Nuxt bundles into `.output/server` or the assets Expo exports, is stored and restored with the rest, so a cached build runs like a fresh one. Files Git doesn't track that match a task's own `outputs` are no longer among its inputs, so an output folder missing from `.gitignore` doesn't keep the task from being cached.
- **Ready checks:** `ready = { log = "…" }` matches the text with the colour codes left out, so Angular's dev server, which colours part of its "Local:" line, is seen as ready. The Rspack and webpack plugins' `dev` is ready once the first build has `compiled`, and the React Router plugin's `start` once `react-router-serve` prints its address, so tasks that depend on them know when they're up.
- **Nuxt plugin:** `dev` is ready when Nuxt prints "Ready in", once it answers requests, instead of at its "Local:" address, which comes several seconds earlier.
- **TypeScript plugin:** in a package whose `tsconfig.json` lists `references`, such as a Vite app, `typecheck` runs `tsc -b --noEmit`, which checks the referenced projects. `tsc --noEmit` checked nothing there, so type errors passed.
- **`typescript:library`:** with tsdown, the library builds `dist/index.js`, the file its `exports` name, instead of `dist/index.mjs`, so an app that runs the built library finds it.
- **Astro plugin:** `typecheck` waits for the site's `build`, so `astro check` and `astro build` no longer run at the same moment and fail on Windows over the files both write in `node_modules/.astro`.
- **Astro template:** the app has a `typecheck` script and `@astrojs/check`, so `astro check` checks the app instead of asking to install it and passing.
- **`nestjs:resource`:** the new module is added to the `imports` of the app's `app.module.ts`, so its routes answer instead of returning 404. Its imports end in `.js` only when the app's own do, so its test runs under ts-jest in an app made by `nestjs:app`.
- **`react-router:route`:** in an app that lists its routes in `app/routes.ts`, as the React Router template does, the route is added there, so it's served and `typecheck` finds its `./+types` file.
- **`nuxt:page`:** in an app whose `app.vue` still shows `<NuxtWelcome />`, the welcome screen is replaced with `<NuxtPage />`, so the new page is shown instead of the welcome screen.
- **`next:page`:** a page with a dynamic segment, such as `posts/[id]`, reads its `params` inside `<Suspense>`, so it builds in an app with `cacheComponents`, as create-next-app makes them, instead of stopping the build.
- **`angular:library`:** the library's `package.json` points `module` and `typings` at what ng-packagr builds, so an app that depends on it can import it instead of failing with "Could not resolve".
- **`react-native:screen` and `react-native:component`:** in an app that keeps its code in `src`, as create-expo-app makes it, the screen goes in `src/app` and the component in `src/components`, where Expo Router and the app look. A component's test sets Jest, `jest-expo` and React Native Testing Library up when the package doesn't have them, and imports its globals from `@jest/globals`, so it runs and typechecks.
- **`svelte:component`:** in a package without Vitest, such as the SvelteKit template's app, the component's test comes with Vitest, Testing Library, a `test` script and a `vitest.config.ts`, so it runs and `typecheck` passes.
- **`react:component`, `react:hook` and `react:context`:** a package that gets Vitest from a test also gets a `vitest.config.ts` that leaves `e2e` out, so Playwright's tests aren't run by Vitest.
- **`axle release`:** a `Cargo.toml` under `alsoUpdate` also gets the `Cargo.lock` beside it updated, so the tagged commit builds with `cargo build --locked`.
- **Log and profile files:** `--log-file` and `--profile` create the `.axle` folder when their file goes there, and a file written elsewhere in the repository that Git doesn't ignore warns with [`run-file-is-an-input`](https://axlers.dev/docs/messages/run-file-is-an-input/), since it would make the next run miss the cache.
- **`axle release add`:** without `--message` it names `axle release add --help`, where it named `axle why miss --help`.
- **`react:app` with Next.js:** the app gets the `AGENTS.md` that `next dev` writes on its first start, so starting it doesn't leave a new file for Git, and its `typecheck` runs after `build`, which writes the route types a page from `next:page` needs.
- **Conformance plugin:** a name under `[plugins.conformance]` that isn't a rule is only warned about, and the other rules are still checked.
- **`playwright:setup`, `python:app` and `python:library`:** they end by naming the step still to do: `playwright install` for the browsers, and `uv lock` for the project's lock file.
- **`jest:setup` and `vitest:setup`:** each stops when the package already tests with the other, found by its name in `package.json` where there's no config file, so a package doesn't end up with two test runners on the same files. Generators list such tools under `conflictingDependencies`.
- **`axle create` in a folder named like a dependency:** `axle create next` names the root package `next-monorepo`, so Yarn can install the `next` the app depends on.
- **`axle create` without an install:** when the install fails or is skipped, `Next:` lists the `format` script after the install, since the new files aren't formatted until the formatter is there.
- **`react:app` with Playwright:** `playwright.config.ts` starts the app with the repository's package manager, such as `pnpm run dev`, where it always used npm.
- **Python plugin:** a request whose method isn't text is refused with a clear message.

### Other changes

- **Look:** the graph page, the run report, the Generate form, the VS Code and JetBrains graph views and the terminal output share the website's black-and-white look: white cards on a grey page, with colour only for a task's state. They're light only, and the terminal no longer gives each task's label a colour of its own. The labels and messages on those pages are shorter, and both editors' Marketplace pictures and descriptions are redone to match.
- **Logo:** Axle has a new black-and-white logo, a task graph of two cached tasks feeding a third, on the website, its favicon, the README and the editor extensions' icons.
- **Website:** axlers.dev has a new homepage and a light, black-and-white look across the docs, with a version banner, a Plugins menu for official and community plugins, and package manager commands that remember your choice.
- **Axle Cloud:** axlers.dev has an Axle Cloud page at `/cloud`, a pricing page at `/pricing`, the Terms of Service at `/terms-of-service` and the Privacy Policy at `/privacy-policy`, an Axle Cloud link in the header, and a band on the homepage. The docs have an Axle Cloud section: getting started, runs and insights, builds, the cache, access tokens, trusted CI, members and roles, single sign-on, alerts, billing and your account.

## 1.0.0

### Breaking changes

- **Angular and React Native plugins:** the task that serves an app is named `dev`, as in every other plugin, instead of `serve` and `start`. Rename it in `dependsOn` and in scripts that call `axle run`, or keep the old name with `dev = "serve"` or `dev = "start"` under the plugin in `axle.toml`.
- **Astro and Svelte plugins:** the task that checks types is named `typecheck` instead of `check`, and `svelte:app` and `astro:app` write a `typecheck` script.

### Features

- **`axle generate`:** after a generator adds a project or changes a `package.json`, Axle installs, adds the official plugins for the frameworks the new code uses, and runs the `format` task of each package it wrote to. pnpm no longer stops on the build scripts of new dependencies: they're listed under `allowBuilds` in `pnpm-workspace.yaml` as `false`, and named. `--no-install` skips all three.
- **Generators:** a script generator gets the repository's `root`. A `choices = "packages"` variable can list in `uses` the dependencies a package needs to be offered, so `react:component` offers only React packages, and config packages are never offered. `next` in `generator.toml` prints what's left to do after a run, such as registering a NestJS module. A script generator can return `{ missing: "..." }` for a file that's written only when it isn't there yet, and gets each project's module `type`.
- **Official plugins:** the Go, Cargo, .NET and Python plugins give every project `lint` and `format` tasks, Go and .NET apps get a persistent `dev` task, and the Python plugin runs pytest and Ruff when a project uses them.
- **Generated code:** components, hooks and contexts from `react:*` and `vue:component` go into the chosen package's `src`, with explicit return types and a test that runs in jsdom, and set Vitest and Testing Library up when the package doesn't have them. `vitest:test` adds Vitest when it's missing. `angular:component` and `angular:service` take PascalCase names. `eslint:setup` and `typescript:setup` work in JavaScript packages, and `typescript:app` with Express tells `dev` when the server is listening.
- **`axle create`:** a new monorepo lets pnpm and Yarn install `@axle-rs/*` the day it's released, even when they wait a few days before installing new versions.

### Fixes

- **Vite plugin:** a library, whose Vite config sets `build.lib`, gets only a `build` task, without a `dev` server that serves nothing and takes the port an app would use.
- **Ready timeout:** a persistent task waits 180 seconds instead of 60 to be ready, so a first `dev` that compiles a large app isn't cut off.
- **Packages:** `axle generate package` writes exports that point editors and `development` builds at `src` and everything else at `dist`, and a `.gitignore` that leaves `dist` out. The built-in app has a `start` script and a `dev` that restarts on change.
- **Cargo plugin:** `Cargo.lock` is never among a task's inputs, so the first build of a standalone crate doesn't miss the cache on its next run.
- **Workspace patterns:** a pattern whose folder holds Cargo, Go, .NET, Python, Gradle or Maven projects no longer warns that it matches no package.
- **Owners plugin:** a misspelled setting, such as `defualt`, is an error instead of being ignored, and a plugin that refuses its settings points at them in `axle.toml`.
- **Generate form:** Generate stays disabled while an option is missing or invalid, a value that breaks a pattern is explained in words, small text meets 4.5:1 contrast, and the form fits an editor's side panel.
- **Gradle and Maven generators:** after a run, they say the project builds with the `gradle` or `mvn` on the `PATH`, and how to add the wrapper that pins its version.
- **Yarn:** under Yarn 2 or later, a plugin runs a tool its package depends on from that package, instead of with `yarn run -T`, which only finds tools the root depends on.
- **Templates:** every root has a `typecheck` script where its apps check types, the Vue app's scripts are named `test` and `typecheck` like the others', the Angular root's `dev` runs the plugin's `dev` task, and the dependencies are at their latest versions. TypeScript is held at 6.0, which typescript-eslint supports, the Express apps print "Listening on" without the `debug` package, and the NestJS template drops `@nestjs/observe`.

## 0.2.0

### Breaking changes

- **Svelte plugin:** the SvelteKit plugin is now the Svelte plugin, `@axle-rs/plugin-svelte`, added with `axle add svelte`, and its generator is `svelte:route`. Replace `[plugins.sveltekit]` in `axle.toml` with `[plugins.svelte]`.

### Features

- **Templates:** the templates built on React, Vue or Svelte get the React, Vue or Svelte plugin too, so their generators, such as `react:component`, work in a new monorepo, and the `sveltekit` template gets the renamed Svelte plugin.
- **Generate form:** the VS Code extension and the JetBrains plugin show every generator in one form, in the editor's light or dark theme: the repository's own first, then each plugin's, then the built-in ones. Each option is drawn by its kind, the files it would write appear beside the form, highlighted and with line numbers, as it's filled in, and the bar at the bottom holds the matching `axle generate` command. In JetBrains IDEs it opens in an editor tab. Each section of the list folds away. The generators of official and community plugins that aren't added yet are listed last, in two folded sections, with a button that adds the plugin, and once it's added, its generators join the form while it's open, and what's filled in stays. `axle generate --html` prints the form as one page.
- **Generators:** a variable in `generator.toml` can have a `kind`, `text`, `choice`, `choices` or `yes-no`, `help` shown under its question while it's asked, a `group`, and `advanced`, which lays out the editors' form and keeps its default in a terminal, `when`, which asks it only when earlier answers call for it, and `titles`, the names shown for its choices. A terminal asks a `choices` variable as a list to tick and a `yes-no` one as a yes or no question. A generator with `creates = "app"` or `"package"` starts a new project in its own folder and links it to the config packages, which `--dry-run` and the form's preview show too, ends with "✓ Created apps/web in 1.2s" when a framework's own tool made it, and `axle generate app` and `package` offer it, as in `axle generate app web --with react:app`. A script generator can return `{ json: { ... } }` for a file, which adds the keys a JSON file is missing, in alphabetical order where its keys already are, and keeps the rest, and a `.gitignore` it writes where one is already there gets only the lines it's missing. A generator that has both `creates` and `destination` is a mistake. A script generator gets each package's dependencies with its name and path, the repository's package manager and the version of Axle running it. A plugin's `title` names its generators in the Generate form.
- **Adding plugins from generators:** `axle generate` lists the official and community plugins that aren't in `axle.toml` yet, with their generators, and `axle plugins` lists each official and community plugin's generators. The community Detox and Rolldown plugins ship `detox:setup` and `rolldown:setup`. Naming a generator of an official or community plugin that isn't in `axle.toml` yet, such as `axle generate vue:app web`, asks whether to add the plugin first, and `--add` adds it without asking. `axle add` adds an official or community plugin at Axle's own version when it's published, and the latest otherwise, so a plugin that follows Axle's versions matches the Axle that adds it. Without a terminal, it stops with [`plugin-not-added`](https://axlers.dev/docs/messages/plugin-not-added/).
- **Official plugins:** they ship generators for the apps, libraries and files you write most:
    - apps: `angular:app`, `astro:app`, `nestjs:app`, `svelte:app`, `typescript:app`, and `go`, `cargo`, `dotnet`, `python`, `gradle` and `maven` apps;
    - libraries: `angular:library`, `svelte:library`, `typescript:library`, and `go`, `cargo`, `dotnet`, `python`, `gradle` and `maven` libraries;
    - pages and routes: `next:page`, `next:layout`, `next:route-handler`, `next:server-action`, `nuxt:page`, `nuxt:server-route`, `svelte:route`, `astro:page`, `react-router:route` and `react-native:screen`;
    - pieces: `angular:component`, `angular:service`, `astro:component`, `svelte:component`, `react-native:component`, `nestjs:resource` and `storybook:story`;
    - tests: `vitest:test`, `jest:test`, `playwright:test` and `cypress:test`;
    - setup, which adds a tool to a package, and stops with [`already-set-up`](https://axlers.dev/docs/messages/already-set-up/) when the package has it, or a tool that does the same job, such as Jest for `vitest:setup`, as the files in its `conflicts` show: `eslint:setup`, `oxlint:setup`, `prettier:setup`, `biome:setup`, `stylelint:setup`, `typescript:setup`, `vitest:setup`, `jest:setup`, `playwright:setup`, `cypress:setup`, `storybook:setup`, `prisma:setup` and `docker:dockerfile`.
- **React plugin:** a new official plugin, with no tasks, that ships `react:app`, with Vite, Next.js, React Router, Rsbuild, Rspack or webpack, `react:native-app` with Expo, which keeps the Babel 7 Expo needs even beside apps on Babel 8, `react:library`, `react:component`, `react:hook` and `react:context`.
- **Svelte plugin:** SvelteKit 3 apps, which keep their settings in `vite.config` instead of `svelte.config`, get their tasks too, and `svelte:app` and `svelte:library` make them.
- **Vue plugin:** a new official plugin, with no tasks, that ships `vue:app`, with Vite, Nuxt or Rsbuild, `vue:library`, `vue:component` and `vue:composable`.
- **Docker plugin:** a Dockerfile that runs `axle prune` is built with the repository's root as its context, so it can copy and prune the whole repository, and `docker:dockerfile` writes one that prunes the repository, installs and builds with the repository's package manager, then runs the app or serves its files.
- **JetBrains plugin:** **Show Version**, in the **Tools | Axle** menu, shows the plugin's version, like **Axle: Show Version** in VS Code.
- **Release groups:** each of the `[[release.groups]]` can have its own `alsoUpdate`, for the files whose version follows a `fixed` group's.
- **`axle generate`:** with no generator named, a terminal asks which one to run, and stopping at any question prints "Stopped. Nothing was written." A package made with `axle generate package` uses TypeScript when the repository shares a TypeScript config.
- **Error messages:** a mistyped command or option suggests the one that was meant, as in "Did you mean axle list?", and names the command's own `--help`, and an unknown key in `axle.toml` names the close one, such as `dependsOn` for `dependOn`. A `--json` error has the `hint` too, and the Generate form shows it under the message.

### Fixes

- **Workspaces:** a new repository whose `apps/*` and `packages/*` have no packages yet, or whose folders don't exist, no longer warns that the patterns match nothing on every command.
- **`axle create`:** the new repository's first branch is `main`, unless Git's `init.defaultBranch` says otherwise, and a repository with nothing to build yet ends with `axle generate app` as the next step. It formats the new repository with the formatter you chose before the first commit, so the template's files follow its settings and a first `axle run format` changes nothing.
- **Formatting:** the shared Prettier, Oxfmt and Biome configs of a new repository lay code out the way the generators write it, with 4 spaces, single quotes and no semicolons, Biome accepts decorators on parameters, and Oxfmt keeps the order of `package.json`. JSON files that `axle create` and `axle generate` write are laid out the way the formatters lay them out, and a package made with `axle generate package` lists its dependencies in alphabetical order.
- **Prettier plugin:** `format` and `format:check` skip what the repository's `.gitignore` and the package's own ignore, such as build output, and the `format` script a new repository writes does too.
- **Angular plugin:** a package with an `angular.json` that isn't an Angular workspace, such as the shared Biome config's settings for Angular, no longer gets Angular's tasks.
- **Shared lint configs:** the ESLint, Oxlint and Biome configs of a new repository skip Storybook's `storybook-static` output, like `dist` and `build`, and Biome no longer asks a NestJS app to import the classes it injects with `import type`, which would break them.
- **`axle run`:** a single task no longer says "up to 1 at once", and a run stopped before any task finished says "Stopped 1 task" instead of reporting none.
- **TypeScript plugin:** packages whose scripts already run `svelte-check`, `vue-tsc`, `astro check` or `nuxt typecheck` no longer get a second `typecheck` task that fails on their files.
- **Plugins:** when two plugins give one package a task of the same name, such as ESLint and Oxlint both adding `lint`, Axle warns with [`task-from-two-plugins`](https://axlers.dev/docs/messages/task-from-two-plugins/) instead of running only one of them without a word.
- **Persistent tasks:** on Windows, dev servers and other persistent tasks stop when Axle is ended by force, instead of running on.
- **`axle prune`:** the copy keeps the presets `axle.toml` extends and the plugins it adds from folders in the repository, so Axle can run in it.
- **`axle sync`:** a new TypeScript reference is written on one line when the file's other references are.
- **VS Code extension:** **Show Task Graph** in the Axle sidebar's title bar asks for a task again, instead of failing with "Cannot read properties of null".

### Other changes

- **Editor extensions:** the VS Code extension and the JetBrains plugin have a version of their own, released apart from Axle's with `editors-v<version>` tags, so they reach the marketplaces only when they change, and a changelog of their own in the marketplaces.
- **Editor extensions:** the JetBrains plugin names its run actions **Run Task** and **Run Task Without Dependencies** like the VS Code commands, and describes itself in its marketplace with the same features as the VS Code extension.
- **Editor extensions:** the task graph in VS Code and in JetBrains IDEs has a new look, with arrows on its lines and the lines of the task under the pointer lit up, and new screenshots show the task list, the task graph and the Generate form in each editor.
- **Generators:** `axle generate ci` offers GitHub Actions as the default provider, and the built-in generators explain their questions. The workflow `axle generate ci` writes no longer starts with a comment, and the Go library generator writes none either.
- **Pages:** the pages `axle graph --format html` and `axle run --summarize` write share the Generate form's colors, fonts, controls and header, follow the system's light or dark theme, and show passed, cached, running and failed tasks in the same colors as the terminal and the website.
- **Plugins:** the official plugins' generators are TypeScript, typed with `GeneratorInput` and `GeneratedFiles`, which `@axle-rs/plugin/generators` exports for anyone writing a generator, and the plugins that ship them need Node.js 22.18 or later.
- **Dependencies:** serde_json 1.0.157, which fixes [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649).

## 0.1.1

### Fixes

- **JetBrains plugin:** the Generate dialog shows its preview, and what it generated, while it's open, instead of staying at "Working out the changes…".

### Other changes

- **Editor extensions:** the VS Code extension and the JetBrains plugin have screenshots, a fuller description that starts with the slogan, and this changelog in their marketplaces. [Editor integration](https://axlers.dev/docs/getting-started/editor-integration/) has install buttons for the VS Code Marketplace, Open VSX and the JetBrains Marketplace.
- **Official plugins:** every plugin's description starts the same way and its keywords list the tools it supports.

## 0.1.0

The first version.

### Features

- **Workspaces:** reads pnpm, npm, Yarn, Bun, nub and aube workspaces with no configuration, single-package repositories, and repositories with no `package.json` that have an `axle.toml`. `projects` adds folders in any language to the graph, and `axle list` shows the packages, their scripts and how they depend on each other.
- **Running tasks:** `axle run` runs scripts in dependency order and in parallel, through the repository's package manager. Tasks can depend on each other, come in variants, have ready checks, retries and timeouts, and be added to packages that don't have the script. `--filter` chooses packages by name, folder, tag, dependencies, dependents or Git range, and `axle exec` runs any command across packages.
- **Affected:** `--affected` and `axle affected` run or list only what a change touches, a lockfile change affects only the packages whose dependencies changed, test tasks can get only the test files a change reaches, and `axle why affected` explains why. `axle affected --exit-code` lets a hosting service skip deploying an app no change reaches.
- **Local cache:** a task whose inputs haven't changed comes back from the cache with its files and output. The hash covers the task's files as Git stores them, its dependency versions, the tasks it waits for and the environment variables it declares, and tasks see only those variables. `axle why miss` explains a miss, `--check-inputs` finds files a task reads without declaring them, and `axle cache` shows and cleans the cache.
- **Remote cache:** a shared cache in a self-hosted `axle-server`, an S3-compatible bucket, an Azure Blob Storage container or a shared folder, with signed and encrypted entries, and `axle link`, `axle unlink` and `axle login` to connect a repository. A cache that fails or stops answering never fails a run.
- **Configuration:** an optional `axle.toml` holds only what Axle can't find out. Settings can also come from flags and `AXLE_*` variables, presets share them with `extends`, `axle show` says where each came from, and `axle init` sets a repository up. Every error and warning has a code and a page saying how to fix it.
- **Terminal UI:** every task with its state beside the selected task's output, with search, pinned tasks side by side, restarting a dev server and typing into interactive tasks. `--log-file` keeps every task's output, `--json` prints a stream of events, `--profile` saves a timeline, and `--summarize` writes a page that shows the run in the browser. Ctrl+C waits for tasks to shut down.
- **Watch mode:** `axle watch` runs again only the tasks whose inputs changed as you save, while dev servers keep running, and `axle exec --watch` reruns a command in the packages a change reaches.
- **Editors:** a VS Code extension, also on Open VSX, and a JetBrains plugin list every task with its cache status, run scripts from `package.json`, show the task graph, run any generator from a form with a preview of every file, and set Axle up in a repository. `axle lsp` checks and completes `axle.toml` as you type, and `axle daemon` keeps editors up to date.
- **Plugins:** plugins in any language find projects, add tasks and dependencies, report on runs, run hooks, and extend generators, `axle sync`, boundaries, migrations and publishing. A plugin can also ship only generators, with no program to run. `axle add` installs them with checked hashes, `axle plugins` lists them with the generators each ships, and `@axle-rs/plugin` and `pnpm create axle-plugin`, with an example generator if you like, help write them.
- **Official plugins:** Angular, Next.js, Nuxt, SvelteKit, Astro, React Router, NestJS, React Native, Storybook, Vite, webpack, Rspack, Rsbuild, Rollup, esbuild, tsdown and tsup, TypeScript with `tsc` library builds, Jest, Vitest, Playwright, Cypress, ESLint, Oxlint, Biome, Prettier, Stylelint, Prisma, Docker, code owners and conformance, and Cargo, Go, Python with uv or Poetry, .NET, Gradle and Maven projects in the same graph and cache.
- **New monorepos:** `pnpm create axle` asks what you're building and creates a monorepo from a template for Next.js, React, React Router, Vue, Nuxt, Angular, SvelteKit, Astro, Express, NestJS, Expo, a TypeScript library or an empty workspace, with apps in `apps/`, libraries in `packages/`, shared lint, format and TypeScript settings in config packages, an `axle.toml` with the official plugins for its tools and the schema line editors complete it from, a CI workflow and a first commit.
- **Generators:** `axle generate` creates packages, apps, CI workflows for GitHub Actions, GitLab CI and Bitbucket Pipelines, and files from the repository's own or a plugin's generators. `axle generate app` starts an app with its framework's own tool, under the same names as the templates, or copies one, then links it to the config packages, `axle generate package --with library` starts a tsdown and Vitest library, and `axle generate move` and `remove` move a package with every path that points into it, or remove one nothing depends on.
- **Keeping a repository in shape:** `axle sync` keeps `tsconfig.json` references and other files in step, `axle migrate` updates a repository for a newer Axle and moves projects to new versions of their tools, `axle import` brings in another repository with its history, and `axle boundaries` enforces which projects may depend on which and finds undeclared imports.
- **Releases:** `axle release` versions the packages that changed, from their commits or change files, with pre-releases and release groups, updates their dependents, changelogs and lockfile in one tagged commit, and `axle release publish` publishes them in dependency order and creates GitHub or GitLab releases.
- **CI and Docker:** `axle prune` writes a copy of the repository with only an app and what it needs, split for Docker's layer cache. `--shard` spreads a run over parallel CI jobs, and pull requests on GitHub, GitLab, Bitbucket, Azure Pipelines and Buildkite find their base branch on their own.
- **Exploring:** `axle graph` draws the project and task graphs as text, DOT, Mermaid, JSON, HTML or SVG, or opens them in the browser. `[proxy]` serves a run's dev servers on one address, and runs can be traced in OpenTelemetry.
- **AI agents:** `axle mcp` lets coding agents list, explain and run tasks, and `axle setup agents` configures them. Every page of the documentation is also published as Markdown, and `axle docs` finds pages from the terminal.
- **Installing:** `@axle-rs/axle` on npm installs the prebuilt binary for macOS, Linux and Windows on x64 and Arm. The binaries, the `axle-server` image and the VS Code extension carry the licenses of what's built into them and build provenance attestations. `axle info` helps with bug reports, and `axle completion` completes commands in the shell.
