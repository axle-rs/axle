# Plugins

Axle's official plugins, one folder each, written in the language their ecosystem uses. Community plugins live in their own repositories and are listed in [community](community). [official.json](official.json) lists the official ones that are released, with their generators, for `axle plugins`, `axle add` and the generators `axle generate` offers from plugins that aren't added; a test checks the generators against each plugin's `generators` folder.

The plugins in TypeScript share [testing.mts](testing.mts), which their end-to-end tests use to bundle the plugin, write a sample repository, install it with npm and run the real `axle` binary on it.

To write a plugin, start from `pnpm create axle-plugin`, or `npm create axle-plugin@latest`, `yarn create axle-plugin` or `bun create axle-plugin`.
