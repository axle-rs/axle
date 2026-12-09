# axle-migrate

Rewrites the settings in an `axle.toml` written for an earlier version of Axle, for `axle migrate`. It edits the TOML with `toml_edit`, so comments, formatting and the order of keys stay.

- `settings` runs every migration over one file and returns the new text with a line for each change, refusing a file that sets both a key's old and new names. The first renames `env` and `passThroughEnv` at the root to `globalEnv` and `globalPassThroughEnv`.
- `plugins` reads the `[plugins]` tables, so the engine can ask each plugin to migrate its settings, and `with_plugin_settings` writes a plugin's new settings back into its table, keeping `source`, `hash` and `timeout`.

`axle-engine` finds the files to migrate, the root `axle.toml` and the presets it extends from the repository, and asks the plugins; see [docs/design/12-generators-and-migrations.md](../../docs/design/12-generators-and-migrations.md).
