# axle-boundaries

Checks which projects may depend on which, using tags, and catches imports of packages a project does not declare, for `axle boundaries`. It reads no files: the engine gives it the projects, their tags and the dependencies with where each comes from.

- `Rule` is one of `[[boundaries.rules]]`: a tag, the tags a dependency must have one of, and those it may not have. `broken` checks a dependency against every rule and returns a `Problem` for each it breaks.
- `import` sorts an import specifier into a relative path, a package or something to leave alone, such as Node.js's built-in modules, `node:` and subpath imports. `package_name` takes the package's name from a specifier, shared with the import scanning of `scanImports`.
- `declares` says whether a `package.json` declares a package, counting its `@types` package, and `ignored` matches `ignoreImports` patterns.
- `undeclared` and `crossing` make the problems for an undeclared import and a relative import into another package.

See [docs/design/13-boundaries.md](../../docs/design/13-boundaries.md).
