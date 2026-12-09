# Design: Docker and CI helpers

An image of one app shouldn't need the whole monorepo, and a hosting service shouldn't deploy an app nothing changed. `axle prune` is for the first and `axle affected --exit-code` for the second.

## What the user sees

```sh
axle prune @acme/web --docker
axle affected --exit-code @acme/web
```

- `axle prune <package>...` writes a copy of the repository into `out`, or `--out`, with the packages named, the workspace packages they depend on, the root's files and a lockfile trimmed to them.
- `--docker` writes what installing needs into `out/json` and the whole copy into `out/full`, so a `Dockerfile` installs from the first and Docker's cache keeps that layer until a dependency changes.
- `axle affected --exit-code` exits with 1 when any package is affected and 0 when none is. Given package names, only those count. Vercel's Ignored Build Step and Netlify's `ignore` command build on 1 and skip on 0, and an error also exits with 1, so a build goes ahead whenever Axle can't tell.

## Choosing the files

- The packages kept are those named and everything they depend on in the workspace, through the same dependencies `axle graph` shows, projects and `implicitDependencies` included, and the workspace packages their `package.json` names even where `axle.toml` takes a dependency away, so the lockfile still matches.
- The files are the ones Axle already hashes: what Git tracks, plus new files `.gitignore` doesn't ignore, or, outside Git, every file `.gitignore` doesn't ignore. So `node_modules`, build output and secrets kept out of Git stay out of the copy. A link to a file the copy could hold anyway, one inside the repository that `.gitignore` doesn't ignore, is copied as that file; other links, links to folders and submodules are left out, so a link can't carry a secret into the image.
- A file is kept when the package that owns it, the deepest one whose folder holds it, is kept. A file outside every package is kept when it's at the root, or under `patches` or `.yarn` without its cache and install state, which installing may need. Other root folders, such as `tools` or `.github`, are left out: a build that needs one makes it a package or copies it itself.
- `json` holds every `package.json`, the lockfile and the files the package managers read while installing: `pnpm-workspace.yaml`, `.npmrc`, `.pnpmfile.cjs`, `.yarnrc`, `.yarnrc.yml`, `bunfig.toml`, `patches` and `.yarn`.

## Trimming the lockfile

`axle-prune` trims the lockfile as text, or edits the JSON of `package-lock.json` and `bun.lock` in place, keeping every line it keeps exactly as it was, so the package manager sees a lockfile it could have written:

- It reads the lockfile with `axle-lockfiles`, as `--affected` does, for the root and the kept packages, which gives every entry they use, directly or through other dependencies.
- `pnpm-lock.yaml` keeps the kept importers and the `packages` and `snapshots` entries used. A first YAML document, which pnpm writes for its own `configDependencies`, is kept as it is.
- `package-lock.json` keeps the root, the kept workspace folders, links to them and the `node_modules` entries used, but not those nested under an entry that goes. Its older `dependencies` tree, in version 2, is trimmed the same way.
- `yarn.lock` keeps the kept workspaces' entries and the resolutions used, for Yarn 1 and later. A Yarn 1 block is kept when any of its descriptors, aliases included, is used, and a Yarn 4 `patch:` entry when the entry it patches is.
- `bun.lock` keeps the kept `workspaces` and the `packages` used, but not those nested under a package that goes.

Entries of the workspace patterns, such as `packages/*`, stay as they are: they match only the folders that are there. Installing with `--frozen-lockfile`, `npm ci` or `--immutable` works on the copy, which the package manager tests check with pnpm, npm, Yarn 1, Yarn 4 and Bun.

## Without devDependencies

`--production` makes a copy for an image that only runs the app:

- Every kept `package.json`, the root's included, is written without `devDependencies`, edited in place so the rest stays as it was. A name also under `dependencies` or `optionalDependencies` still counts as installed.
- Packages are kept by following only what's still installed: a workspace package named only under `devDependencies`, whether through `package.json` or a dependency `axle.toml` adds on the same package, isn't kept.
- Before trimming, each kept importer's own entry loses its development dependencies: the `devDependencies` block of a `pnpm-lock.yaml` importer, the `devDependencies` of a `package-lock.json` workspace entry and of a `bun.lock` workspace, and, in a Yarn 4 workspace entry, whose `dependencies` mix both kinds, every dependency and `dependenciesMeta` entry its `package.json` no longer names. A Yarn 1 lockfile has no workspace entries; its trimming starts from the ranges that are left. Trimming then follows only what's left, so packages only development tools use go too.

Every package manager checks at a frozen install that each workspace's dependencies in the lockfile match its `package.json`. A lockfile still listing `devDependencies` the `package.json` dropped would fail that check, and one missing entries a `package.json` still names would too, so both are edited together. The package manager tests install each copy with `pnpm install --frozen-lockfile --prod`, `npm ci --omit=dev`, `yarn install --frozen-lockfile --production` with Yarn 1, `yarn install --immutable` and `yarn workspaces focus --all --production` with Yarn 4, and `bun install --frozen-lockfile --production`.

## Safety

- The output folder must be new or empty, and can't be the repository, a folder around it or a folder inside `.git`, so nothing of the repository is overwritten. Axle checks the folder after resolving `..` and links in its path.
- Everything is chosen and the lockfile trimmed before the first file is written. If writing fails, Axle removes what it wrote, including the folders it made for `--out`; a folder that was there and empty is emptied again, not replaced.

## Out of scope

- Pruning Bun's older binary `bun.lockb`: Bun converts it to `bun.lock` with `bun install --save-text-lockfile`.
- Pruning the lockfiles of plugins, such as `uv.lock`: a plugin's projects are copied with their own lockfiles as they are.
- Dependencies on folders that aren't workspace packages, through `file:` or `link:`: those folders aren't copied, and making them workspace packages brings them in.
