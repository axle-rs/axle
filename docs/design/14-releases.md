# Design: releases

Publishing from a monorepo means working out which packages changed, giving each a new version, updating the packages that depend on them, writing changelogs, tagging, and publishing in the right order. `axle release` does all of it from the history the repository already has.

## What the user sees

```sh
axle release --dry-run
axle release
git push --follow-tags
axle release publish
```

- `axle release` works out a new version for each package that changed since its last release, writes it to its `package.json`, updates the ranges of the packages that depend on it, writes each package's `CHANGELOG.md`, commits all of it as `chore(release): …`, and tags each new version. `--dry-run` prints the versions and changelogs, and changes nothing.
- `axle release publish` publishes every package whose version is tagged at the current commit and isn't `private`, with the repository's package manager, in dependency order, skipping versions the registry already has, so it can run again after a failure. With `hosting` set, it also creates a GitHub or GitLab release for each tag, with its changelog. Plugins that can `publish` get every released package too, for registries Axle doesn't know.
- Settings go under `[release]` in the root `axle.toml`:

```toml
[release]
mode = "independent" # or "fixed": every package gets the same version
versions = "commits" # or "changes": from change files
changelog = true
hosting = "github" # or "gitlab"; leave out for no hosting release
alsoUpdate = ["Cargo.toml"]
tag = "{name}@{version}" # v{version} in fixed mode

[[release.groups]]
name = "sdk"
packages = ["@acme/sdk-*"]
mode = "fixed"
```

### Versions from commits

- Each package's commits are those since its last tag that change files in its folder. Commits follow [Conventional Commits](https://www.conventionalcommits.org/): `feat` is a minor change, `fix` and `perf` a patch, and `!` after any type or a `BREAKING CHANGE:` or `BREAKING-CHANGE:` footer a major one. Other types don't release anything on their own.
- A version below 1.0.0 moves its minor number for a breaking change and its patch number for anything else, as is usual for 0.x.
- Tags are `<name>@<version>` in `independent` mode, such as `@acme/ui@1.4.0`, and `v<version>` in `fixed` mode. A package with no tag yet releases everything in its history.

### Versions from change files

```sh
axle release add ui=minor web=patch --message "Buttons take an icon."
```

- With `versions = "changes"`, each change is a Markdown file in `.changes/`, written by `axle release add` or by hand, with the packages it bumps and how in its front matter. `axle release` adds them up, writes their text into the changelogs and deletes them.

```markdown
---
'ui': minor
'web': patch
---

Buttons take an icon.
```

### What else changes

- A package that depends on a released package, in `dependencies`, `peerDependencies` or `optionalDependencies`, gets the new version in its range, keeping its `^`, `~` or `=`, and a patch release of its own with the line "Updated dependencies". Ranges in `devDependencies` are updated too, without a release. Ranges using `workspace:` stay as they are; the package manager replaces them when it publishes.
- In `fixed` mode every package gets the highest bump any change needs. The commits counted are all those since the last `v<version>` tag, wherever they change files, since a fixed release is one version of the whole repository, and the changelog is the root's `CHANGELOG.md`.
- `alsoUpdate` lists more files whose version follows a `fixed` release, such as `Cargo.toml` or a `gradle.properties`: on each line that mentions `version`, in any case, the current version is replaced with the new, as a whole version, so `10.3.0` isn't touched when the version is `0.3.0`.
- Changelogs are dated today, or from `SOURCE_DATE_EPOCH` when it's set, so a release can be repeated exactly.
- `private` packages are versioned but never published.

### Pre-releases

```sh
axle release --pre beta   # 1.2.0 with a feature: 1.3.0-beta.0
axle release              # 1.3.0-beta.1
axle release --pre rc     # 1.3.0-rc.0
axle release --graduate   # 1.3.0
```

- Versions follow Semantic Versioning 2.0.0: pre-release and build parts are read, versions are ordered by its precedence, and build metadata is ignored when comparing and dropped from a new version. A number that would overflow stops the release instead of staying where it is.
- `--pre <name>` makes every package the release includes a pre-release `<version>-<name>.<n>`. From a stable version, the bump picks the version as usual and `n` is 0. From a pre-release, the version stays when it already holds the bump (`1.3.0-beta.1` holds a minor or a patch, not a major), and `n` goes up by one with the same name or starts at 0 with another; otherwise the version is bumped from the stable one and `n` is 0. A result that isn't higher than the current version, such as `alpha` after `beta`, stops the release.
- Without an option, a package already on a pre-release continues it under the same name; a stable package gets a stable release.
- `--graduate` gives every package on a pre-release its stable version, even without new changes, or the version its new changes call for if that's higher. Other packages are released as usual.
- Each pre-release gets its own changelog section. The stable section collects the entries of the pre-release sections above the last stable one, then the new entries, without repeats, so it reads as one release.
- `axle release publish` passes `--tag <name>` to the package manager for a pre-release, so it's never `latest`; the name must be one npm takes as a tag, and a hand-written pre-release without one goes under `next`. GitHub releases of pre-releases are marked `prerelease`.

### Release groups

```text
sdk
  @acme/sdk-node  3.0.0 to 3.1.0
  @acme/sdk-web   3.0.0 to 3.1.0

Outside any group
  util  1.0.0 to 1.0.1
```

- `[[release.groups]]` names sets of packages, by name or glob. Each can set `mode`, `versions`, `tag` and `changelog`; what it leaves out comes from `[release]`, and packages outside every group follow `[release]`. A package matched by two groups is an error, `package-in-two-release-groups`; a pattern that matches nothing, two groups with one name, a format without `{version}` and two sets of packages that would get the same tags are `release-settings-have-a-mistake`.
- A `fixed` group is one unit: one version, the highest of its packages with the highest bump, commits from its packages' folders since its last tag `<group>@<version>`, and its section in each package's `CHANGELOG.md`. A `fixed` repository with groups counts the commits outside the grouped folders.
- Dependents are released across groups, as within one.
- `--group <name>` releases one group. Ranges elsewhere still follow it; packages outside it aren't released. A change file naming packages inside and outside the group is rewritten to keep the outside ones.
- With groups, the plan is printed by group, groups first in their order and then the packages outside every group.

## How it works

- **Plain Git.** Tags are read with `git tag --list`, commits with `git log` limited to the package's folder, and the release is one commit with an annotated tag for each new version, so `git push --follow-tags` sends them.
- **Edits in place.** `package.json` files are edited with the same syntax tree as `axle sync`, so their formatting stays, and all files are written at once through `edits::write`.
- **Publishing runs the package manager.** `npm publish` (also for Yarn 1, whose `yarn publish` asks for a version), `pnpm publish --no-git-checks` (CI often checks out a tag, not a branch), `yarn npm publish` or `bun publish`, in the package's folder. Before each, Axle asks the registry, taken from `publishConfig`, `.npmrc` or `npm_config_registry` as the package manager would, or npmjs.org, for the package's abbreviated metadata and skips a version that's already there, sending only the token `.npmrc` gives for that registry.
- **Plugins publish elsewhere.** The `publish` request gives a plugin every package tagged at the commit, with its version, folder and `private`, and `dryRun`; it answers with a line for each thing it did.
- **Hosting releases use the API.** GitHub with `GITHUB_TOKEN` at `GITHUB_API_URL` or `https://api.github.com`, GitLab with `GITLAB_TOKEN` or `CI_JOB_TOKEN` at `CI_API_V4_URL` or `https://gitlab.com/api/v4`, for the repository `origin` points to, at the current commit, so a tag that isn't pushed yet isn't made on another commit. A release that's already there is skipped, so publishing can run again; GitHub's 422 counts as that only when it says `already_exists`.

## Code

- **`axle-release`:** reading and ordering versions, reading Conventional Commits, bumping versions and pre-releases, adding up change files, changelog sections and collecting pre-release sections, and the plan of a release by package or fixed group, from data it's given.
- **`axle-config`:** `[release]`, `[[release.groups]]` and the schema.
- **`axle-plugin`:** the `publish` request.
- **`axle-engine`:** gathering tags, commits and change files, planning the edits, the release commit and tags, and publishing.
- **`axle-cli`:** `axle release`, `axle release add` and `axle release publish`.
- **Website:** a reference page, the `[release]` keys, the `publish` request, and a page for each message.

## Tests

- **Versions:** each commit type, breaking changes, 0.x, change files, fixed mode, dependents.
- **The command:** a fixture repository with tagged releases and new commits gets the right versions, ranges, changelogs, commit and tags; `--dry-run` writes nothing; a second run releases nothing.
- **Publishing:** packages already in a fake registry are skipped, private ones too, and the hosting release is created at a fake API.
- **Axle itself:** `axle release --dry-run` in this repository, in `fixed` mode with `alsoUpdate`, plans one version for every package.
- **Pre-releases:** SemVer parsing and precedence, overflow, every step from stable to pre-release to graduation, names that go backwards, the collected changelog, and publishing under the dist-tag with npm and Bun.
- **Groups:** a fixed and an independent group with a custom tag beside ungrouped packages, `--group` with commits and with change files, a fixed repository that leaves grouped folders out, and each settings mistake.

## Out of scope

- Release branches, such as releasing patches of 1.x after 2.0.0.
- A pre-release mode kept in a file: the version itself says a package is on a pre-release.
- Publishing to registries other than npm without a plugin.

## Decisions

1. **Commits by default, change files as an option.** Repositories that already write Conventional Commits get releases for free; teams that want to write each change for users choose change files.
2. **Releasing and publishing are two steps.** The release commit can be reviewed and pushed, or run in a pull request, before anything reaches a registry, and publishing can be retried on its own.
3. **One commit, many tags.** A release is one reviewable change, and each package's tag still says exactly which commit it was released from.
4. **Pre-releases are options, not a mode in a file.** `--pre beta` and `--graduate` work the same with commits and change files, and need no state beyond the versions themselves: a package on `1.3.0-beta.1` is in a beta. A pre-release mode kept in `.changes` would only work with change files and could disagree with the versions.
5. **A pre-release continues without an option.** Once a package is on a beta, `axle release` in CI keeps making betas, and only `--graduate` makes it stable, so a stable version is never released by accident. Stable packages stay stable unless `--pre` is given.
6. **One changelog section per pre-release, collected on graduation.** People trying a beta see what each one changed; people on stable versions see everything since the last stable version in one section. Collecting from the changelog rather than the history works the same for change files, which are deleted by each pre-release.
7. **The pre-release name is the dist-tag.** `beta` is what people install with `@beta`, so the name has to be one npm takes as a tag, which is checked before anything changes.
8. **Groups are `[[release.groups]]` with the same keys as `[release]`.** A group reads like a smaller `[release]`, and leaving a key out takes the repository's, so most groups need only `name`, `packages` and `mode`.
9. **A fixed group is tagged with its own name.** `v<version>` belongs to a fixed repository; `<group>@<version>` keeps two fixed groups and the repository apart without settings, and `tag` changes it when needed. Tags that could clash are refused before anything is written.
10. **A fixed group's changelog goes into each of its packages.** Groups have no folder of their own, and each published package then carries the history of its version.
11. **`--group` keeps the rest of a change file.** Deleting a file that also names packages outside the group would lose their change; rewriting it keeps it for their release.
