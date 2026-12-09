# axle-release

Works out versions and changelogs for `axle release`.

It reads and orders versions as Semantic Versioning 2.0.0 says, reads Conventional Commits and change files, bumps versions, with the usual rule for versions below 1.0.0, makes and graduates pre-releases, plans which packages a release includes, by package or by fixed release group, including those that depend on a released package, and writes changelog sections, ranges and other files' versions. It works on data it's given and reads no files; `axle-engine` gathers the tags, commits and manifests and writes the result. See the [design](../../docs/design/14-releases.md).
