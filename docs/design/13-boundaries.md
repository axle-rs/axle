# Design: boundaries

A large repository stays healthy when its layers only depend on each other one way and every package says what it uses. Boundaries are rules on which tags may depend on which, and checks them, with the imports each package doesn't declare, in one command that CI runs.

## What the user sees

```sh
axle boundaries
axle boundaries --filter web
axle boundaries --json
```

- Rules go under `[boundaries]` in the root `axle.toml`. Each says which projects it's about, by tag, and the tags they may depend on, or may not:

```toml
[[boundaries.rules]]
tag = "type:app"
allow = ["type:lib", "type:util"]

[[boundaries.rules]]
tag = "scope:billing"
deny = ["scope:shop"]
```

- `tag` is a tag, or `*` for every project. `allow` lists the tags a dependency must have one of; `deny` lists tags no dependency may have. A project matched by several rules must satisfy each. Tags come from `tags` in a package's `axle.toml` or a project's `axle.toml`, as they do for `--filter tag:…`.
- `axle boundaries` checks every dependency between projects: those in `package.json`, `implicitDependencies`, those plugins find, and those in the imports of JavaScript and TypeScript files, whether or not `scanImports` is on. Each broken rule is the error `boundary-broken`, naming the project, the file and line that add the dependency, and the rule:

```
error: apps/web/src/admin.ts:3 imports admin, but projects tagged type:app may only depend on type:lib or type:util
hint: Move what web needs from admin into a project tagged type:lib or type:util, or change the rule in axle.toml.
```

- It also checks each import against the package that makes it:
    - `undeclared-import`: a file imports a package, from the workspace or npm, that neither its `package.json` nor the root's lists in `dependencies`, `devDependencies`, `peerDependencies` or `optionalDependencies`. Imports of Node.js's built-in modules, of the package itself, subpath imports such as `#utils`, and specifiers with a scheme such as `node:` or `virtual:` are fine. A package that has `@types/x` declared may import `x`.
    - `import-crosses-package`: a relative import such as `../../ui/src/button` reaches into another package's folder, bypassing its `package.json` and exports.
- `[boundaries] ignoreImports` lists specifiers to leave alone, with `*`, such as `["src/*", "@app/*"]` for path aliases that look like package names; those starting with `~`, `_`, `/` or `@/` are left alone anyway. `undeclaredImports = false` turns off the import checks, keeping only the rules.
- Plugins that can `check` add rules of their own, such as the conformance plugin's; each broken one is `plugin-rule-broken`, an error or a warning, naming the plugin and the rule. The [plugins design](08-plugins.md#decisions) says why they run here rather than in a command of their own.
- Every problem is printed, then Axle exits with 1; with none it prints how many projects, dependencies and imports it checked. `--filter` and `--affected` check only the chosen projects. `--json` prints the counts and `problems`, each with `code`, `project`, `file`, `line`, `message` and `hint`.

## How it works

- **The graph is the one `axle run` uses.** `axle-engine` loads the repository as usual, then asks where each edge came from: the `package.json` dependency, the `axle.toml` with `implicitDependencies`, the plugin, or the file and import. An edge with several sources is reported once, at the first of: `package.json`, `implicitDependencies`, an import, a plugin.
- **Imports come from `axle-imports`.** It reads each JavaScript and TypeScript file once and keeps the specifiers in `.axle/imports.json` until the file changes, so checking a large repository again is fast. Lines are worked out only for the imports that break a rule, by searching that file.
- **Rules are data in `axle-boundaries`.** The engine gives it the rules, each dependency with its two sides, their tags and where it comes from, and the names a package declares, and it returns the problems. It reads no files, so it's tested on its own.
- **The checks are errors, not warnings.** A repository adds rules to enforce them; `ignoreImports` and `undeclaredImports` are the way out.

## Code

- **`axle-boundaries`:** rules, matching tags, checking edges and imports, Node.js's built-in modules, and the problems.
- **`axle-config`:** `[boundaries]` with `rules`, `ignoreImports` and `undeclaredImports`, and the schema.
- **`axle-engine`:** the sources of each edge, and planning `axle boundaries` over the chosen projects.
- **`axle-cli`:** `axle boundaries` with `--filter`, `--affected` and `--json`.
- **Website:** a reference page, the `[boundaries]` keys, and a page for each message.

## Tests

- **Rules:** `allow`, `deny`, `*`, several rules, projects without tags, and edges from each source, in `axle-boundaries`.
- **Imports:** undeclared workspace and npm packages, `@types`, built-in modules, `node:`, subpath imports, self-imports, relative imports into another package, and `ignoreImports`.
- **The command:** a fixture repository with a broken rule fails with the project, file, line and fix, as text and JSON; fixing it passes; `--filter` checks only the chosen projects.

## Out of scope

- Reading `paths` from `tsconfig.json` to resolve aliases; `ignoreImports` covers them.
- Checking imports in languages other than JavaScript and TypeScript; a plugin's dependencies are checked against the rules.
- An editor or language server diagnostic for each problem.

## Decisions

1. **`allow` and `deny` on tags, nothing else.** Most repositories need "apps use libraries" and "these scopes stay apart", and two keys say both. Rules on names or folders can come later as more keys.
2. **Imports are checked even with `scanImports` off.** `scanImports` changes the task graph, which a repository may not want; checking imports changes nothing but the report.
3. **Undeclared npm packages count too, the root's count as declared.** A package that relies on another package's dependency works until the package manager changes its layout, which is the bug this catches. Node.js always finds the root's dependencies, and repositories keep shared tools such as test runners there, so those are fine.
