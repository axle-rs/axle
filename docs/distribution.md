# Distribution

Axle is written in Rust but most of its users work in JavaScript and TypeScript, so it ships the way Biome and esbuild do: prebuilt binaries delivered through npm. Nobody needs Rust installed to use it.

## Channels

| Channel               | Name                          | What users run                                                                                                 |
| --------------------- | ----------------------------- | -------------------------------------------------------------------------------------------------------------- |
| npm                   | `@axle-rs/axle`               | `pnpm add -D @axle-rs/axle`, or the npm, Yarn, Bun, nub or aube equivalent, then `axle`                        |
| npm                   | `create-axle`                 | `pnpm create axle`, `npm create axle@latest`, `yarn create axle` or `bun create axle`, to start a new monorepo |
| npm                   | `@axle-rs/plugin`             | the TypeScript kit for writing plugins, added to a plugin's own dependencies                                   |
| npm                   | `create-axle-plugin`          | `pnpm create axle-plugin`, or the npm, Yarn, Bun, nub or aube equivalent, to start a new plugin                |
| npm                   | `@axle-rs/plugin-<name>`      | the official plugins, such as `@axle-rs/plugin-python`, which `axle add <name>` downloads                      |
| GitHub Releases       | `github.com/axle-rs/axle`     | download the `axle` or `axle-server` binary for their system                                                   |
| GitHub Packages       | `ghcr.io/axle-rs/axle-server` | `docker run ghcr.io/axle-rs/axle-server`, to host a remote cache                                               |
| VS Code Marketplace   | publisher `axle-rs`           | install "Axle" in VS Code                                                                                      |
| Open VSX              | namespace `axle-rs`           | install "Axle" in Cursor, VSCodium and Windsurf                                                                |
| JetBrains Marketplace | plugin `dev.axlers.axle`      | install "Axle" in IntelliJ IDEA, WebStorm and the other JetBrains IDEs                                         |

Axle isn't published to crates.io; it's installed from npm or as a prebuilt binary.

## How the npm package finds the binary

`@axle-rs/axle` is a small launcher. Each supported system gets its own package containing only that system's binary, named after Node's platform and architecture, for example `@axle-rs/axle-win32-x64` or `@axle-rs/axle-darwin-arm64`. They are listed as optional dependencies, so the package manager installs only the one that matches.

When a user runs `axle`, the launcher finds that package's binary and runs it with the same arguments, passing the exit code through. It passes SIGTERM and SIGHUP on to axle, but not Ctrl+C: the terminal already sends that to axle, and a second one would make it stop at once instead of shutting tasks down. Setting `AXLE_BINARY` to an executable's path skips the lookup, which is how local development and the end-to-end tests run a freshly built binary.

## Releases

Axle releases itself: the root `axle.toml` sets `[release]` to one version for everything but the editors, with GitHub releases. That version is kept in every `package.json` and the root `Cargo.toml`. The VS Code extension and the JetBrains plugin are the `editors` release group: they share a version of their own, kept in `editors/vscode/package.json` and `editors/jetbrains/gradle.properties`, so they reach the marketplaces only when they change.

To release, on an up-to-date `main` with nothing uncommitted:

```sh
pnpm axle release --dry-run
pnpm axle release
git push --follow-tags
```

`axle release` works out the next versions from the commits since the last tags, writes them everywhere, commits and tags `v<version>` for Axle and `editors-v<version>` for the editors, each only when it has changes. A commit counts for the editors when it changes `editors/vscode`; for a change only in `editors/jetbrains`, add a change file with `pnpm axle release add axle=patch -m "..."`, where `axle` is the VS Code extension's package name. `pnpm axle release --group editors` releases only the editors. The website's examples name Axle's current version too, such as `npm:@axle-rs/plugin-python@1.0.0`: `node scripts/docs-version.ts` moves them to the new one, and a test fails until it has. For a version of your choosing, such as the first, set it in those files by hand, commit, then `git tag -a v1.0.0 -m v1.0.0` and push the tag. The `## <version>` section of `CHANGELOG.md` becomes the GitHub release's notes. The editors' changes go in `editors/vscode/CHANGELOG.md`, by hand like the root one, and its `## <version>` section becomes the notes of their GitHub release.

Two other repositories follow each Axle version. `axle create` downloads the templates from the `v<version>` tag of [axle-rs/axle-templates](https://github.com/axle-rs/axle-templates), and from its `main` when that tag isn't there, so tag the templates with the same version once the release workflow has published the official plugins: `axle create` adds a template's plugins from npm, and a plugin that isn't there yet is left for `axle add`. The community Detox and Rolldown plugins in [axle-rs/axle-plugins](https://github.com/axle-rs/axle-plugins) have Axle's version too; its README says how to release them.

Pushing a `v<version>` tag runs these jobs of [the release workflow](../.github/workflows/release.yml):

- **Binaries** builds `axle` and `axle-server` for macOS, Linux and Windows on x64 and Arm, writes `THIRD-PARTY-LICENSES.md` for the crates in them with [cargo-about](https://github.com/EmbarkStudios/cargo-about), from `about.toml` and `about.hbs`, packs each system's pair with it into `axle-v<version>-<os>-<cpu>.tar.gz`, and attests each archive's build provenance.
- **npm and GitHub release** makes the per-system packages with [`scripts/platforms.ts`](../scripts/platforms.ts) and publishes them, then runs `axle release publish` for every package that isn't private, creates the GitHub release and attaches the archives with a `SHA256SUMS`.
- **axle-server image** builds the image on x64 and Arm, with the licenses in `/usr/share/doc/axle-server`, pushes both to `ghcr.io/axle-rs/axle-server`, tags them together as the version and, unless it's a pre-release, `latest`, and attests the image's build provenance.

Pushing an `editors-v<version>` tag, or running the workflow by hand from the Actions tab, runs the others:

- **Editors' version and GitHub release** reads the version from `editors/vscode/package.json`, checks that `editors/jetbrains/gradle.properties` and the tag have the same one, and stops otherwise. For a tag, it creates the GitHub release, unless the Axle run already has.
- **VS Code extension** packages it once, with `THIRD-PARTY-LICENSES.md` for the npm packages it bundles, written by [`scripts/third-party.ts`](../scripts/third-party.ts), and its `CHANGELOG.md`, which the marketplaces show as its changelog, attests its build provenance and publishes the same file to the VS Code Marketplace and Open VSX.
- **JetBrains plugin** signs it and publishes it to the JetBrains Marketplace, with the version's section of `editors/vscode/CHANGELOG.md` as its change notes.

The editor READMEs show screenshots from `editors/vscode/images` and `editors/jetbrains/images`. The VS Code README links them by their full `raw.githubusercontent.com` address, because the marketplaces show the README without the rest of the repository; the images stay out of the extension's package.

Each step skips what's already published, so a failed run can be run again. Pre-releases, such as `v1.1.0-beta.0`, go to npm under their name as the tag, and to GitHub and `ghcr.io`. The editors' pre-releases, such as `editors-v1.1.0-beta.0`, go nowhere, since the editor marketplaces don't take such versions.

The npm packages are published with provenance. The binaries aren't signed with an Apple or Microsoft certificate, so a binary downloaded in a browser meets Gatekeeper or SmartScreen; [installation](https://axlers.dev/docs/getting-started/installation/#download-a-binary-instead) says how to run it and how to verify an attestation. `plugins/official.json` lists the official plugins by npm package without a version, so `axle add` picks the one at its own version, or the latest when there's none.

### What publishing needs

The workflow's publishing jobs run in a GitHub environment named `release`, which holds these secrets:

| Secret                           | Where it comes from                                                            |
| -------------------------------- | ------------------------------------------------------------------------------ |
| `NPM_TOKEN`                      | an npm granular access token that can publish to `@axle-rs` and `create-axle*` |
| `OVSX_PAT`                       | an Open VSX access token of a member of the `axle-rs` namespace                |
| `JETBRAINS_MARKETPLACE_TOKEN`    | a JetBrains Marketplace permanent token                                        |
| `JETBRAINS_CERTIFICATE_CHAIN`    | the certificate chain the plugin is signed with                                |
| `JETBRAINS_PRIVATE_KEY`          | the private key of that certificate                                            |
| `JETBRAINS_PRIVATE_KEY_PASSWORD` | the private key's password                                                     |

The VS Code Marketplace needs no secret: it trusts the workflow itself. On the `axle-rs` publisher's **Trusted Publishing** page, a policy for GitHub Actions names the repository `axle-rs/axle`, the workflow `release.yml` and the environment `release`, and the workflow publishes with `vsce publish --oidc`.

Open VSX publishes only to a namespace whose owner has signed its publisher agreement. To publish there:

1. Sign in to [open-vsx.org](https://open-vsx.org) with the GitHub account that will publish.
2. Under **Settings**, log in with an Eclipse account, creating one if needed with the same GitHub account, and sign the **Eclipse Foundation Open VSX Publisher Agreement**.
3. Under **Settings | Access Tokens**, create a token and save it as `OVSX_PAT`.
4. Create the namespace with `npx ovsx create-namespace axle-rs -p <token>`.
5. To have the namespace shown as verified, ask to own it in an issue on [EclipseFdn/open-vsx.org](https://github.com/EclipseFdn/open-vsx.org/issues).

The JetBrains Marketplace takes a plugin's first version only through its website, so upload the first `axle-jetbrains-<version>.zip` from `editors/jetbrains/build/distributions` by hand; the workflow publishes every version after it. The `ghcr.io/axle-rs/axle-server` package is private when first pushed: make it public in the organization's package settings.
