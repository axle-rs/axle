# axle-package-manager

Works out which package manager a JavaScript monorepo uses: npm, pnpm, Yarn, Bun, nub or aube. nub and aube keep the lockfile a repository already has, so `lockfiles` lists every one they read, and their own `nub.lock` and `aube-lock.yaml` have the shape of `pnpm-lock.yaml`.
