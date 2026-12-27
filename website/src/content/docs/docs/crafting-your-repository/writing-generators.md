---
title: Writing generators
description: Give every new component, package or service the same start, with templates the whole team runs through axle generate.
---

A generator is a folder of templates that [`axle generate`](/docs/reference/generate/) fills in. Keeping one in the repository means every new component, package or service starts the way the team agreed, with its tests and settings, instead of being copied from whichever one was nearest.

## A first generator

List the generator in the root `axle.toml`, under the name you'll run it by:

```toml
[generators.component]
path = "tools/generators/component"
```

The name can't be `package`, `app`, `ci`, `move` or `remove`, which are built in, or have a `:` in it.

In that folder, `generator.toml` says what the generator is for, where its files go and which values it needs:

```toml
description = "A React component with a test"
destination = "{{ folder(package) }}/src/components"

[variables.name]
prompt = "The component's name"
pattern = "[A-Z][A-Za-z0-9]*"

[variables.package]
prompt = "Which package"
choices = "packages"
```

The templates go in `files/`, laid out as they'll be written:

```text
tools/generators/component/
├── generator.toml
└── files/
    └── {{ kebab(name) }}/
        ├── {{ kebab(name) }}.tsx
        └── {{ kebab(name) }}.test.tsx
```

with `{{ kebab(name) }}.tsx` holding:

```tsx
export function {{ pascal(name) }}({ children }: { children: React.ReactNode }) {
    return <div className="{{ kebab(name) }}">{children}</div>
}
```

Then `axle generate component DatePicker --set package=web` writes `packages/web/src/components/date-picker/date-picker.tsx` and its test, and `axle generate` lists the generator with its description.

## Placeholders

`{{ name }}` is a variable's value, in file names, folder names, the files themselves and `destination`. A filter changes how it's written, and filters can wrap each other, as in `{{ upper(snake(name)) }}`:

| Filter   | `DatePicker` becomes | `user-profile` becomes |
| -------- | -------------------- | ---------------------- |
| `kebab`  | `date-picker`        | `user-profile`         |
| `snake`  | `date_picker`        | `user_profile`         |
| `camel`  | `datePicker`         | `userProfile`          |
| `pascal` | `DatePicker`         | `UserProfile`          |
| `upper`  | `DATEPICKER`         | `USER-PROFILE`         |
| `lower`  | `datepicker`         | `user-profile`         |

Words are split at spaces, punctuation and changes from lower to upper case, so `HTMLParser` is `html-parser` in kebab case.

`folder` turns a package's name into its folder, so `{{ folder(package) }}` is `apps/web` for the package `@acme/web` in `apps/web`. Use it with a variable whose `choices` are `"packages"`, since a package's name and folder often differ.

Only a variable's name, a filter around one, or a quoted text counts as a placeholder; any other text between `{{` and `}}` stays as it is, so JSX such as `style={{ margin: 0 }}` needs nothing. To write a placeholder itself into a file, quote the braces: `{{ "{{" }} name }}` is written as `{{ name }}`. A placeholder for a variable the generator doesn't have, or a filter that doesn't exist, is a [mistake](/docs/messages/generator-has-a-mistake/) that names the file and line, and nothing is written.

A template whose name ends in `.template` loses that ending, so `package.json.template` is written as `package.json`. That keeps the generator's own folder from looking like a package, or a test file, to the tools that read the repository.

## Variables

Each `[variables.<name>]` table is one value the generator needs, asked for in the order they're listed. A variable's name has letters, digits and `_`, and doesn't start with a digit.

| Key        | Meaning                                                                                                                                                                 |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `prompt`   | the question asked; the variable's name when it's left out                                                                                                              |
| `help`     | a sentence shown under the question, and after a value that doesn't match `pattern`                                                                                     |
| `kind`     | `text`, `choice`, `choices` or `yes-no`; see below                                                                                                                      |
| `pattern`  | a [regular expression](https://docs.rs/regex/latest/regex/#syntax) the whole value must match; say in `help` what fits                                                  |
| `choices`  | a list of the values allowed, such as `["css", "none"]`, or `"packages"` for the name of a workspace package other than a config package, such as `@repo/eslint-config` |
| `uses`     | with `choices = "packages"`, the packages that a project must depend on to be offered, such as `["next"]`; when none does, every package is offered                     |
| `titles`   | the names to show for some of `choices`, such as `{ next = "Next.js" }`; the value is still the choice itself                                                           |
| `default`  | the value used when none is given; a terminal offers it, so pressing Enter takes it                                                                                     |
| `group`    | the heading the variable is shown under in the editors' Generate form                                                                                                   |
| `advanced` | `true` to fold the variable away in the editors' form until it's opened, and take its `default` in a terminal without asking; `--set` still gives it                    |
| `when`     | the values of earlier variables that make this one asked at all                                                                                                         |

The `kind` says what sort of value the variable takes. Left out, it's `choice` when there are `choices` and `text` otherwise.

| Kind      | Value                                               | Asked with                        |
| --------- | --------------------------------------------------- | --------------------------------- |
| `text`    | any text, matching `pattern` when there is one      | a text field                      |
| `choice`  | one of `choices`                                    | a list to pick one from           |
| `choices` | none, one or more of `choices`, separated by commas | a list to tick any number in      |
| `yes-no`  | `true` or `false`                                   | a yes or no question, or a switch |

A `yes-no` variable's `default` is `true` or `false`, and a `choices` one's is a list, such as `["test"]`. Neither has to be answered: left out, it's its `default`, or nothing for `choices` and `false` for `yes-no`.

`when` keeps a question away until it matters. Each key is a variable listed before this one, and each value is the value, or a list of values, that shows it:

```toml
[variables.styles]
prompt = "How it's styled"
choices = ["css-modules", "tailwind", "none"]

[variables.theme]
prompt = "Read colors from the theme"
kind = "yes-no"
when = { styles = ["css-modules", "tailwind"] }
```

A variable that isn't asked takes its `default`, or nothing, or `false`, the same as one left out. For a `choices` variable, `when` holds when any of the values listed is ticked.

`destination` in `generator.toml` is the folder the files go in, relative to the repository root, and may use placeholders. Left out, the files go in the root. `--folder` on the command line puts them somewhere else.

## A new app or package

A generator that starts a whole project says so with `creates`, `"app"` or `"package"`, instead of a `destination`:

```toml
description = "A service with its tests"
creates = "app"

[variables.name]
prompt = "The service's name"
```

It needs a `name` variable. Its files go in a new folder named after it, in the workspace's apps or packages folder, such as `apps/billing` for `billing` or `packages/ui` for `@acme/ui`, or in the folder `--folder` gives, and `axle generate` stops if a package of that name is already there. Axle links the new project the same way as [`axle generate app`](/docs/reference/generate/): its `tsconfig.json` extends the repository's shared one, and it uses the repository's config packages, if it has them. Those changes are among the files `--dry-run` and the editors' preview show.

The built-in `app` and `package` generators offer these generators too, so `axle generate app web --with react:app` hands the new app to `react:app`.

## A tool in a package

A generator that sets a tool up in a package that's already there, such as `oxlint:setup`, lists the files that mean the package already has the tool, or one that does the same job, under `conflicts`, relative to its `destination`:

```toml
description = "Sets Oxlint up in a package"
destination = "{{ folder(package) }}"
conflicts = [".oxlintrc.json", "oxlint.config.ts", "oxlint.config.mts"]
```

When one of them is there, `axle generate` stops with [`already-set-up`](/docs/messages/already-set-up/) and writes nothing, so the package doesn't end up with two configs for the same job.

A tool that works without a config file is found by its name in the package's `package.json` instead. List such tools under `conflictingDependencies`, as `jest:setup` does for Vitest:

```toml
conflictingDependencies = ["vitest"]
```

The generator stops the same way when the package has one of them in its `dependencies` or `devDependencies`.

## What's left to do

A generator can't change code it didn't write, such as the module that lists an app's routes. `next` names what the person still has to do, with the same `{{ }}` as file templates, and `axle generate` prints it after writing:

```toml
next = ["Add {{ pascal(name) }}Module to the imports of src/app.module.ts."]
```

## After writing

When the files change a `package.json`, `axle generate` installs the dependencies at the repository's root, adds the [official plugins](/docs/reference/plugins/) that know the frameworks and tools the new code uses, and runs the `format` task of the packages it wrote to. `--no-install` leaves all three out.

## In an editor

The [VS Code extension and the JetBrains plugin](/docs/getting-started/editor-integration/) show every generator in one Generate form: the repository's own first, then each plugin's, then the built-in ones. Each variable is drawn by its kind, under its `group`, with its `help` below it, and `when` shows and hides it as the form is filled in. The files it would write appear beside the form as they change, and the bar at the bottom holds the same `axle generate` command, ready to copy.

## Generators in TypeScript

When templates aren't enough, such as for a file that depends on the other packages, a generator can have `generator.ts`, or `generator.js` or `generator.mjs`, instead of `files/`. Its default export gets the values, the workspace's packages, the repository's package manager, such as `pnpm`, and the version of Axle running it, and returns each file's path, relative to `destination`, with its contents:

```ts
import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

export default function ({
    variables,
    projects,
}: GeneratorInput<{ name: string }>): GeneratedFiles {
    const imports = projects.map((project) => `import '${project.name}'`).join('\n')
    return { [`${variables.name}.ts`]: `${imports}\n` }
}
```

`GeneratorInput` and `GeneratedFiles` come from `@axle-rs/plugin/generators`, in [`@axle-rs/plugin`](/docs/reference/plugins/), a development dependency. `GeneratorInput` takes the type of `variables`, with a union of the values for each choice, and has `projects`, each with its `name`, `path`, `dependencies` and `type`, `module` or `commonjs` from its `package.json`, `root`, the repository's absolute path, so it can read the files a package already has, `packageManager`, which is `npm`, `pnpm`, `yarn`, `bun`, `nub` or `aube`, and `axleVersion`.

Axle runs it with Node.js, from the generator's folder, so Node 22.18 or later is needed for TypeScript. It can be `async`, and anything it prints is ignored. It has 30 seconds, and when it throws, takes longer or returns something else, `axle generate` stops with [`generator-failed`](/docs/messages/generator-failed/) and what it printed on standard error. The files it returns are written the same way as templates: never over a file that's there, and only inside the repository.

A file's contents can also be `{ json: { ... } }`, which adds to a JSON file instead of writing a new one:

```ts
export default function (): GeneratedFiles {
    return {
        'eslint.config.js': 'export default []\n',
        'package.json': {
            json: {
                scripts: { lint: 'eslint .' },
                devDependencies: { eslint: '^10.16.0' },
            },
        },
    }
}
```

Each key the file doesn't have yet is added, in objects nested as deep as the value is, and what the file already has stays as it is, with its comments and formatting. A key added to an object whose keys are in alphabetical order, such as `devDependencies`, goes in its place; anywhere else, it goes at the end. When the file isn't there, it's written with the value. In a `package.json`, a package in `dependencies` or `devDependencies` that the repository already uses gets the range it uses there, so one repository doesn't end up with two versions of TypeScript. That's how setup generators, such as `eslint:setup`, add scripts and packages to a package that already has a `package.json`.

A `.gitignore` works the same way without `json`: when the folder already has one, only the lines it doesn't have yet are added at its end, so `storybook:setup` can ignore `storybook-static/` in a package that ignores other things too.

A file whose contents are `{ missing: "..." }` is written only when it isn't there yet, and left as it is otherwise, such as the layout `astro:page` wraps a page in. A file whose contents are `{ update: "..." }` replaces one that's already there, such as the module `nestjs:resource` adds its own module to; the script reads the file from `root`, and `--dry-run` shows the change as a diff. Plain text never overwrites a file.

## Generators in a plugin

A plugin ships generators in the folder its `axle-plugin.toml` names with `generators`. Each folder in it with a `generator.toml` is a generator, listed as `<plugin>:<folder>` and written the same way as the repository's own. The editors' Generate form groups them under the plugin's `title`, such as React for `react`. [Writing a plugin](/docs/extending-axle/writing-a-plugin/#generators) shows how to add them.
