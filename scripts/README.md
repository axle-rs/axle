# axle-scripts

The helper scripts behind `pnpm clean`, `pnpm bootstrap`, `pnpm vscode`, packaging, releases and the editor icons. Each is TypeScript, which Node.js runs as it is, with its tests in `test/`. `test/identity.test.ts` also fails when Axle's description, keywords or homepage differ between Cargo, npm, the editors and the website, or when a plugin's description and tags leave out its tool or generators.

| Script            | What it does                                                                                                                                                                                  |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `bootstrap.ts`    | installs the Rust toolchain, the Rust crates and the npm packages, and turns on the Git hook                                                                                                  |
| `clean.ts`        | deletes build outputs, caches and dependency folders, and nothing else                                                                                                                        |
| `docs-version.ts` | moves the Axle and plugin versions in the website's examples to the current version, after a release; a test fails while one differs                                                          |
| `icons.ts`        | copies the logo, `website/src/assets/logo.svg`, into the JetBrains plugin and the website's favicon, and draws the VS Code extension's PNG icon from it, on a white tile, with Edge or Chrome |
| `if-installed.ts` | runs a plugin's tests only when its toolchain is installed, or always with `AXLE_TEST_TOOLCHAINS` set                                                                                         |
| `java-shared.ts`  | copies the code the Gradle and Maven plugins share into a plugin's `src` and `generators`, before its tests run and before it's packed                                                        |
| `licenses.ts`     | writes `LICENSE.md`, both licenses in one file, into a package before it is packed                                                                                                            |
| `platforms.ts`    | makes the npm package for each system's `axle` binary, with its third-party licenses, and lists them in `@axle-rs/axle`, when the release workflow publishes                                  |
| `third-party.ts`  | writes `THIRD-PARTY-LICENSES.md` into a package that bundles npm packages, the VS Code extension, with each one's license                                                                     |
| `vscode.ts`       | opens a VS Code window with the extension loaded from `editors/vscode`                                                                                                                        |

```sh
pnpm --filter axle-scripts typecheck
pnpm --filter axle-scripts test
```
