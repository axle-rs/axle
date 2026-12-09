# create-axle-plugin

Start a new [Axle](https://axlers.dev) plugin in TypeScript, with tests and a release workflow already set up.

```sh
pnpm create axle-plugin axle-make
```

With npm, Yarn, Bun, nub or aube, run `npm create axle-plugin@latest axle-make`, `yarn create axle-plugin axle-make`, `bun create axle-plugin axle-make`, `nub dlx create-axle-plugin axle-make` or `aube create axle-plugin axle-make`. Without a folder it asks for one. In a terminal it asks whether to add an example generator, and `--generator` adds one anywhere.

The plugin it creates finds a project in each folder with a `Makefile` and adds a task for each target, built on [`@axle-rs/plugin`](https://www.npmjs.com/package/@axle-rs/plugin). It has its tests with Vitest, a build that bundles it into one file Axle runs as it is, and GitHub workflows that test it on every push and publish it to npm when you push a tag. With the example generator, it also ships `generators/project`, which `axle generate <plugin>:project` runs to start a project with a `Makefile`. The [guide to writing a plugin](https://axlers.dev/docs/extending-axle/writing-a-plugin/) takes it from there.

Licensed under MIT or Apache-2.0, at your option.
