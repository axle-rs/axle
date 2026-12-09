# Community plugins

The list of plugins written by the community, in [plugins.json](plugins.json). `axle plugins` and the [plugins page](https://axlers.dev/docs/plugins/) list them, and `axle add <name>` installs one by its name.

To add a plugin, open a pull request that adds it to `plugins`:

```json
{
    "name": "cobol",
    "description": "Builds and tests COBOL programs with GnuCOBOL",
    "source": "npm:axle-plugin-cobol",
    "repository": "https://github.com/example/axle-plugin-cobol",
    "generators": ["program"]
}
```

`name` is what `axle add` takes, and must not be taken by another plugin. `source` is where the plugin is, as in `[plugins]` in `axle.toml`: usually an npm package without a version, so `axle add` picks the latest. The plugin must speak the [plugin protocol](https://axlers.dev/docs/reference/plugins/) and pass its own tests. `generators` lists the generators the plugin ships, by their folder names, so people see them before adding it; leave it out when there are none.
