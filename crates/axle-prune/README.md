# axle-prune

Trims a lockfile to the packages `axle prune` keeps, for pnpm, npm, Yarn and Bun, and for nub and aube, whose own lockfiles have the shape of pnpm's.

`trimmed` takes the lockfile's name, its text and the folders kept, with the ranges each one's `package.json` asks for, and returns the lockfile with only the entries those folders use, directly or through other dependencies. What it keeps is unchanged, so installing with a frozen lockfile works in the pruned copy. For `axle prune --production`, `production_manifest` takes `devDependencies` out of a `package.json` and names the packages that leaves out, and `production_lockfile` takes them out of the kept folders' own entries before trimming, so the lockfile matches the edited `package.json` files. It reads no files; `axle-engine` picks the packages, copies their files and writes the result. See the [design](../../docs/design/15-docker-and-ci-helpers.md).
