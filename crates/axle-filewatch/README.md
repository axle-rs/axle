# axle-filewatch

Watches the repository's files and reports changes, for `axle watch` and `axle daemon`.

`watch(root, ignore)` starts watching every folder of the repository with `notify` and returns a channel of `Changes`: the changed files, relative to the root and sorted, collected until the files have been quiet for 100 milliseconds, so a burst of saves or a branch switch arrives as one batch. Files Git ignores are left out, using every `.gitignore` in the repository and `.git/info/exclude`, read again when one of them changes, and so are `.git`, `.axle`, `node_modules` and the globs of `[watch] ignore`. When the system drops events, a batch has `rescan` set, and the reader should treat everything as changed.

See [docs/design/09-watch-mode.md](../../docs/design/09-watch-mode.md).
