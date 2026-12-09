# axle-lockfiles

Reads pnpm, aube, nub, npm, Yarn and Bun lockfiles and works out which resolved dependencies each workspace package uses, directly and through other packages. Comparing that before and after a lockfile change shows which packages the change reaches, and the local cache hashes the same thing for each task.

It reads `pnpm-lock.yaml` versions 6 and 9 and aube's `aube-lock.yaml` and nub's `nub.lock`, which have the same shape, `package-lock.json` versions 2 and 3, `yarn.lock` from Yarn 1 on, and `bun.lock` up to version 2. Bun's older binary `bun.lockb` is reported as unreadable. A dependency counts by its name and version, or, where npm or Yarn 1 records no integrity for it, as for one fetched from Git, by the address it resolved to, which carries the commit. pnpm 10 and later may write a first YAML document for its own `configDependencies`; `last_document` splits it off, and only the last document is read.
