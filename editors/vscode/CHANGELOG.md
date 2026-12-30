# Changelog

This file lists what changed in each version of the Axle extension for VS Code and the Axle plugin for JetBrains IDEs, newest first, in the sections `axle release` writes: breaking changes, features, fixes and other changes. The two share a version of their own, released apart from Axle's, and work with Axle 0.1.0 and later; the Generate form needs Axle 0.2.0 or later. Versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html). [Axle's changelog](https://github.com/axle-rs/axle/blob/main/CHANGELOG.md) lists what changed in Axle itself.

## 1.1.0

### Features

- **Look:** the task graph and the Generate form have the website's black-and-white look: white cards on a grey page, with colour only for a task's state. They're light only, in a light or a dark editor.
- **Logo:** the extensions' icon is Axle's new black-and-white task graph.

### Other changes

- **Generate form:** its labels and messages are shorter.
- **Marketplaces:** the screenshots are retaken in the new look, and the JetBrains description lists the same features as the VS Code one.

## 1.0.0

### Fixes

- **Generate form:** Generate stays disabled while an option is missing or doesn't have the form it needs, which is said in words instead of as a pattern, the Add plugin button has room above it, small text meets 4.5:1 contrast in both themes, and the form stacks to fit an editor's side panel.

### Other changes

- **Marketplaces:** the screenshots are retaken at 1.0.0, each a whole editor window of the same size, with the task graph no longer cut off.

## 0.2.0

### Features

- **Generate form:** every generator in one form, in the editor's light or dark theme: the repository's own first, then each plugin's, then the built-in ones. Each option is drawn by its kind, the files it would write appear beside the form, highlighted and with line numbers, as it's filled in, and the bar at the bottom holds the matching `axle generate` command. In JetBrains IDEs it opens in an editor tab. Each section of the list folds away. The generators of official and community plugins that aren't added yet are listed last, in two folded sections, with a button that adds the plugin. When `axle.toml` changes, such as after `axle add`, the form lists the new plugin's generators, and keeps what's filled in. It needs Axle 0.2.0 or later, and says so with an older one.
- **JetBrains plugin:** **Show Version**, in the **Tools | Axle** menu, shows the plugin's version, like **Axle: Show Version** in VS Code.

### Fixes

- **VS Code extension:** **Show Task Graph** in the Axle sidebar's title bar asks for a task again, instead of failing with "Cannot read properties of null".
- **VS Code extension:** the status bar shows a run as soon as it ends, even when the system is slow to report the new run file.

### Other changes

- **JetBrains plugin:** its actions **Run Task** and **Run Task Without Dependencies** are named like the VS Code commands, and its marketplace description lists the same features as the VS Code extension's.
- **Task graph:** a new look, with arrows on its lines and the lines of the task under the pointer lit up.
- **Marketplaces:** new screenshots show the task list, the task graph and the Generate form in each editor, and this changelog is the one they show.

## 0.1.1

### Fixes

- **JetBrains plugin:** the Generate dialog shows its preview, and what it generated, while it's open, instead of staying at "Working out the changes…".

### Other changes

- **Marketplaces:** the VS Code extension and the JetBrains plugin have screenshots and a fuller description that starts with the slogan. [Editor integration](https://axlers.dev/docs/getting-started/editor-integration/) has install buttons for the VS Code Marketplace, Open VSX and the JetBrains Marketplace.

## 0.1.0

The first version: a VS Code extension, also on Open VSX, and a JetBrains plugin list every task with its cache status, run scripts from `package.json`, show the task graph, run any generator from a form with a preview of every file, and set Axle up in a repository.
