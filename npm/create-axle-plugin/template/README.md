# {{name}}

An [Axle](https://axlers.dev) plugin. It finds a project in each folder with a `Makefile` and adds a task for each of its targets, run with `make`. Change [src/plugin.ts](src/plugin.ts) to teach Axle what you need; the [guide to writing a plugin](https://axlers.dev/docs/extending-axle/writing-a-plugin/) explains each part.

## Develop

```sh
{{manager}} install
{{run}} test
{{run}} build
```

`{{run}} build` bundles the plugin and the kit into `dist/plugin.js`, the file [axle-plugin.toml](axle-plugin.toml) runs. Axle runs a plugin as it is, without installing its dependencies, so everything it needs is in that one file.

To try it in a repository, build it, then run there:

```sh
axle add <path to {{name}}>
axle list
```

Axle keeps the plugin's answers until a file in its `watch` list or in the plugin's own folder changes, so after a rebuild it asks again.

## Release

The workflows install with `{{install}}`, which needs a lockfile, so commit `{{lockfile}}`.

1. Add `license` and `repository` to `package.json`. npm refuses to publish with provenance unless `repository.url` is the GitHub repository the release workflow runs in.
2. Publish the first version by hand with `npm publish --access public`, then add this repository's `release.yml` as a [trusted publisher](https://docs.npmjs.com/trusted-publishers) of the package on npmjs.com.
3. Raise `version` in `package.json`, commit, then tag and push: `git tag v0.2.0 && git push --tags`. The release workflow tests the plugin and publishes it to npm with provenance.

Repositories then add it with:

```sh
axle add npm:{{name}}
```

which downloads it and writes its `source` and `hash` to their `axle.toml`. To list it among the community plugins that `axle plugins` shows, add it to [plugins/community/plugins.json](https://github.com/axle-rs/axle/blob/main/plugins/community/plugins.json) in Axle's repository.
