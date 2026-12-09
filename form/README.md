# axle-form

The Generate form the VS Code and JetBrains extensions show: the generators grouped by where they come from, in sections that fold away, each one's options as a form, a live preview of the files it would write and the matching `axle generate` command.

It's TypeScript and CSS. `axle-cli`'s build script strips the types from `src/form.ts` and `src/app.ts` and embeds them, with `src/page.html` and `src/style.css`, into one self-contained HTML file, together with the generators. `src/form.ts` holds the logic, tested with Vitest; `src/app.ts` draws the form.

Its colors, fonts and radii come from [`website/src/styles/tokens.css`](../website/src/styles/tokens.css), which `axle-cli` puts before `src/style.css`, so it matches the website and the other pages.

The page runs nothing itself. An editor puts a script where `page.html` has `<!-- HOST -->`, which defines `window.axleHost.post(message)`, and answers through `window.axleForm.receive(message)`:

| Message                                   | From   | Meaning                                                                                          |
| ----------------------------------------- | ------ | ------------------------------------------------------------------------------------------------ |
| `{ kind: "run", id, dryRun, args }`       | page   | run `axle` with `args`, which start with `generate`, and `--json`, adding `--dry-run` when asked |
| `{ kind: "result", id, ok, json, error }` | editor | what that run printed, or why it failed                                                          |
| `{ kind: "open", file }`                  | page   | open a file the generator wrote, relative to the repository's root                               |
| `{ kind: "add", id, plugin }`             | page   | add an official plugin to `axle.toml`, so its generators can run                                 |
| `{ kind: "added", id, ok, error }`        | editor | whether adding it worked, or why not                                                             |
| `{ kind: "generators", generators }`      | editor | the generators again, from `axle generate --json`, after the repository changed                  |
| `{ kind: "theme", theme }`                | editor | `"light"` or `"dark"`, to follow the editor's theme                                              |

Opened in a browser without an editor, the form still works, without the preview.

```sh
pnpm --filter axle-form typecheck
pnpm --filter axle-form test
```
