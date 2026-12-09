# @axle-rs/plugin

The TypeScript kit for writing [Axle](https://axlers.dev) plugins: programs that teach Axle projects, tasks and dependencies it can't see on its own, report on runs, run hooks, run many projects' tasks in one process, keep generated files in step, check the repository's own rules and upgrade the tools they know about. The kit speaks Axle's protocol, JSON-RPC 2.0 over standard input and output, so a plugin is a few functions.

```ts
import { definePlugin } from '@axle-rs/plugin'

const plugin = definePlugin({
    watch: ['**/Makefile'],
    discover: (known, { root }) => [{ name: 'docs', folder: 'tools/docs' }],
    tasks: (projects) => [{ project: 'docs', name: 'build', command: 'make build' }],
})

await plugin.serve()
```

`definePlugin` takes any of `watch`, `discover`, `tasks`, `dependencies`, `report`, `hooks`, `batch`, `migrate`, `publish`, `sync`, `check` and `upgrade`, and tells Axle it can do what it was given. Every function gets the context last: the repository's `root`, the `axle` version and the plugin's `settings`, typed with `definePlugin<Settings>`. While the plugin serves, `console.log` writes to standard error, since standard output carries the protocol.

`start` from `@axle-rs/plugin/testing` runs a plugin in memory the way Axle does, for its tests:

```ts
import { start } from '@axle-rs/plugin/testing'

const axle = await start(plugin, { root: '/path/to/repository' })
await axle.discover([])
await axle.stop()
```

`@axle-rs/plugin/javascript` helps a plugin that adds tasks for a JavaScript tool, such as a test runner, to the packages that have its config:

```ts
import { findConfig, PACKAGE_FILES, toolTask } from '@axle-rs/plugin/javascript'

const plugin = definePlugin({
    watch: ['**/jest.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root }) =>
        projects
            .filter((project) => findConfig(root, project.folder, 'jest.config'))
            .flatMap((project) => toolTask(root, project, { name: 'test', command: 'jest' })),
})
```

`toolTask` runs the tool through the repository's package manager, as `pnpm exec jest`, `npx --no -- jest`, `yarn jest`, `bunx jest`, `nubx jest` or `aube exec jest`, since Axle runs a task's command without `node_modules/.bin` on the `PATH`. With Yarn 2 or later it uses `yarn run -T jest` for a package that doesn't install the tool itself, so the root's copy runs. Given a list of commands, it runs each in turn, joined by `&&`. It leaves the task out when the package's `package.json` has a script of that name that runs something else, so the repository's own script wins. The module also has `packageManager`, `exec`, `packageJson`, `hasDependency`, which says whether a package lists a dependency of any kind, `readOption`, which reads a string option from a config file without running it, `outputGlob`, `outputsFrom`, which gives the outputs for the folder an option names, `taskName`, and `majorVersion` and `withVersions`, which read and set the versions in a `package.json` for `upgrade`.

`@axle-rs/plugin/generators` has the types of a [generator script](https://axlers.dev/docs/crafting-your-repository/writing-generators/#generators-in-typescript): `GeneratorInput`, what its default export gets, and `GeneratedFiles`, what it returns.

```ts
import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

export default function ({ variables }: GeneratorInput<{ name: string }>): GeneratedFiles {
    return { [`${variables.name}.ts`]: 'export {}\n' }
}
```

`discover` may also return `{ projects, lockfiles }` to name the lockfiles its versions came from. Every message of the protocol has its type here too, such as `FoundProject`, `Task`, `TaskSettings`, `RunEvent`, `SyncedFile` and `Violation`.

`pnpm create axle-plugin` starts a plugin with tests and a release workflow. The [guide to writing a plugin](https://axlers.dev/docs/extending-axle/writing-a-plugin/) explains each part, and the [protocol](https://axlers.dev/docs/reference/plugins/#the-protocol) is documented for plugins in other languages.

Licensed under MIT or Apache-2.0, at your option.
