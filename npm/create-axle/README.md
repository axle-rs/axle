# create-axle

The package behind `pnpm create axle`, which starts a new monorepo with [Axle](https://axlers.dev) set up.

```sh
pnpm create axle
```

With npm, Yarn, Bun, nub or aube, run `npm create axle@latest`, `yarn create axle`, `bun create axle`, `nub dlx create-axle` or `aube create axle`.

It runs [`axle create`](https://axlers.dev/docs/reference/create/), which asks where the monorepo goes, what you're building, which template to start from, which package manager and CI service to use, and whether to set up Git and install the dependencies. Give the answers as flags to skip the questions:

```sh
pnpm create axle my-shop --template next-express --ci github
```

The [templates page](https://axlers.dev/docs/getting-started/templates/) lists every template.

Licensed under MIT or Apache-2.0, at your option.
