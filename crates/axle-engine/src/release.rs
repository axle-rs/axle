use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub use axle_release::{Planned, Prerelease, identifier};

use axle_config::{Config, ReleaseGroup, ReleaseMode, VersionSource};
use axle_release::{Bump, Entry, Group, Kind, Package, Unit, Version};
use axle_repository::{PackageKind, PackageManager, Workspace};
use globset::GlobBuilder;
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstObject, CstRootNode};
use serde_json::Value;

use crate::edits::{self, Change, DEPENDENCY_FIELDS, MANIFEST};
use crate::failed::Failed;
use crate::git::git;

pub(crate) const CHANGELOG: &str = "CHANGELOG.md";
const CHANGES: &str = ".changes";
const COMMAND: &str = "axle release";
const README: &str = "README.md";
const CARGO_MANIFEST: &str = "Cargo.toml";
const CARGO_LOCK: &str = "Cargo.lock";
const NAME: &str = "{name}";
const VERSION: &str = "{version}";
const RUNTIME: [&str; 3] = ["dependencies", "peerDependencies", "optionalDependencies"];
#[derive(Debug, Clone)]
pub(crate) struct Releasable {
    pub(crate) name: String,
    pub(crate) folder: String,
    pub(crate) version: Version,
    pub(crate) private: bool,
    pub(crate) registry: Option<String>,
    pub(crate) dependencies: Vec<String>,
    text: String,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub releases: Vec<Planned>,
    pub groups: Vec<String>,
    pub sections: Vec<(String, String)>,
    pub changes: Vec<Change>,
    pub removed: Vec<String>,
    pub tags: Vec<String>,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct Choices {
    pub pre: Prerelease,
    pub group: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Scheme {
    name: String,
    fixed: bool,
    versions: VersionSource,
    tag: String,
    changelog: bool,
    also_update: Vec<String>,
}

impl Scheme {
    pub(crate) fn tag(&self, package: &str, version: &Version) -> String {
        self.format(package).replace(VERSION, &version.to_string())
    }

    pub(crate) fn changelog(&self, package: &Releasable) -> String {
        if self.fixed && self.name.is_empty() {
            CHANGELOG.to_owned()
        } else {
            edits::joined(&package.folder, CHANGELOG)
        }
    }

    fn released(
        &self,
        included: &[&Planned],
        releasable: &[Releasable],
    ) -> (Vec<String>, Vec<(String, Planned)>) {
        let Some(first) = included.first() else {
            return (Vec::new(), Vec::new());
        };
        if !self.fixed {
            return included
                .iter()
                .filter_map(|planned| {
                    let package = find(releasable, &planned.name)?;
                    Some((
                        self.tag(&planned.name, &planned.to),
                        (self.changelog(package), (*planned).clone()),
                    ))
                })
                .unzip();
        }
        let whole = Planned {
            name: self.name.clone(),
            from: included
                .iter()
                .map(|planned| &planned.from)
                .max()
                .unwrap_or(&first.from)
                .clone(),
            ..(*first).clone()
        };
        let mut files: Vec<String> = included
            .iter()
            .filter_map(|planned| find(releasable, &planned.name))
            .map(|package| self.changelog(package))
            .collect();
        files.dedup();
        (
            vec![self.tag("", &whole.to)],
            files
                .into_iter()
                .map(|file| (file, whole.clone()))
                .collect(),
        )
    }

    fn format(&self, package: &str) -> String {
        self.tag
            .replace(NAME, if self.fixed { &self.name } else { package })
    }
}

#[must_use]
pub fn today() -> String {
    let seconds = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|seconds| seconds.trim().parse().ok())
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs())
        });
    axle_release::date(seconds)
}

pub fn plan(
    workspace: &Workspace,
    config: &Config,
    today: &str,
    choices: &Choices,
) -> Result<Plan, Failed> {
    let root = workspace.root.as_path();
    let releasable = releasable(workspace)?;
    let (schemes, member) = schemes(config, &releasable)?;
    let chosen = choices
        .group
        .as_deref()
        .map(|name| chosen(&schemes, name))
        .transpose()?;
    let groups: Vec<Group> = schemes
        .iter()
        .enumerate()
        .map(|(index, scheme)| Group {
            name: scheme.name.clone(),
            fixed: scheme.fixed,
            chosen: chosen.is_none_or(|chosen| chosen == index),
        })
        .collect();
    let packages: Vec<Package> = releasable
        .iter()
        .zip(&member)
        .map(|(package, group)| Package {
            name: package.name.clone(),
            version: package.version.clone(),
            dependencies: package.dependencies.clone(),
            group: *group,
        })
        .collect();
    let mut wanted = commits(root, &packages, &releasable, &schemes, &groups)?;
    let (changed, removed, rewritten) = changes(root, &packages, &schemes, &groups)?;
    for (unit, entries) in changed {
        wanted.entry(unit).or_default().extend(entries);
    }
    let releases = axle_release::plan(&packages, &groups, wanted, &choices.pre)
        .map_err(|problem| Failed::new("release-failed", &problem.message, problem.hint))?;
    if releases.is_empty() {
        return Ok(Plan::default());
    }
    let mut plan = Plan {
        removed,
        changes: rewritten,
        groups: schemes.iter().map(|scheme| scheme.name.clone()).collect(),
        ..Plan::default()
    };
    let versions: BTreeMap<&str, &Version> = releases
        .iter()
        .map(|planned| (planned.name.as_str(), &planned.to))
        .collect();
    plan.changes
        .extend(manifest_changes(workspace, &releasable, &versions)?);
    for (index, scheme) in schemes.iter().enumerate() {
        let included: Vec<&Planned> = releases
            .iter()
            .filter(|planned| planned.group == index)
            .collect();
        let (tags, written) = scheme.released(&included, &releasable);
        plan.tags.extend(tags);
        if scheme.fixed
            && let Some((_, whole)) = written.first()
        {
            for file in &scheme.also_update {
                plan.changes
                    .push(also_updated(root, file, &whole.from, &whole.to)?);
                plan.changes
                    .extend(lock_updated(root, file, &whole.from, &whole.to)?);
            }
        }
        if scheme.changelog {
            for (file, planned) in written {
                let (change, section) = changelog(root, &file, &planned, today)?;
                plan.changes.push(change);
                plan.sections.push((file, section));
            }
        }
    }
    plan.message = format!("chore(release): {}", plan.tags.join(", "));
    plan.changes.sort_by(|one, other| one.file.cmp(&other.file));
    plan.releases = releases;
    Ok(plan)
}

fn manifest_changes(
    workspace: &Workspace,
    releasable: &[Releasable],
    versions: &BTreeMap<&str, &Version>,
) -> Result<Vec<Change>, Failed> {
    let mut changes = Vec::new();
    for package in releasable {
        changes.extend(manifest(
            &package.folder,
            &package.text,
            versions.get(package.name.as_str()).copied(),
            versions,
        )?);
    }
    for package in &workspace.packages {
        let folder = axle_paths::prefix(package.path.as_str());
        if package.kind != PackageKind::Package
            || releasable.iter().any(|found| found.folder == folder)
        {
            continue;
        }
        if let Some(text) = edits::read(&workspace.root, &edits::joined(folder, MANIFEST), COMMAND)?
        {
            changes.extend(manifest(folder, &text, None, versions)?);
        }
    }
    Ok(changes)
}

pub fn release(workspace: &Workspace, plan: &Plan) -> Result<(), Failed> {
    let root = workspace.root.as_path();
    check_clean(root)?;
    check_tags(root, &plan.tags)?;
    edits::write(root, &plan.changes)?;
    let lockfile = match updated_lockfile(workspace, plan) {
        Ok(lockfile) => lockfile,
        Err(failed) => {
            undo(root, plan, "HEAD");
            return Err(failed);
        }
    };
    if let Err(failed) = commit(root, plan, lockfile) {
        undo(root, plan, "HEAD");
        return Err(failed);
    }
    let mut made = Vec::new();
    for tag in &plan.tags {
        if let Err(failed) = committed(root, &["tag", "--annotate", "-m", tag, tag]) {
            for tag in made {
                let _ = git(root, &["tag", "--delete", tag]);
            }
            undo(root, plan, "HEAD~1");
            return Err(failed);
        }
        made.push(tag.as_str());
    }
    Ok(())
}

fn check_clean(root: &Path) -> Result<(), Failed> {
    let status = git(root, &["status", "--porcelain", "--untracked-files=all"])?;
    if !status.status.success() {
        return Err(Failed::new(
            "not-a-git-repository",
            &"axle release needs a Git repository",
            "Run git init in the repository's root, and commit, first.",
        ));
    }
    let status = String::from_utf8_lossy(&status.stdout);
    let changed = status.lines().any(|line| {
        !line.starts_with("??") || line[2..].trim().trim_matches('"').starts_with(CHANGES)
    });
    if changed {
        return Err(Failed::new(
            "release-needs-a-clean-tree",
            &"the repository has changes that aren't committed",
            "Commit or stash them, change files in .changes too, so the release commit holds only the release, then run axle release again.",
        ));
    }
    Ok(())
}

fn check_tags(root: &Path, tags: &[String]) -> Result<(), Failed> {
    for tag in tags {
        let reference = format!("refs/tags/{tag}");
        if tag.starts_with('-')
            || !git(root, &["check-ref-format", &reference])?
                .status
                .success()
        {
            return Err(Failed::new(
                "release-failed",
                &format!("{tag} can't be a Git tag"),
                "Rename the package so its name is a valid Git tag, without ~, ^, :, ?, *, [, spaces or .. in it, and not starting with -.",
            ));
        }
        if git(root, &["rev-parse", "--quiet", "--verify", &reference])?
            .status
            .success()
        {
            return Err(Failed::new(
                "release-failed",
                &format!("the tag {tag} is already there"),
                "A version is only released once. Delete the tag if it was made by mistake, or release the commits after it.",
            ));
        }
    }
    Ok(())
}

fn commit(root: &Path, plan: &Plan, lockfile: Option<&str>) -> Result<(), Failed> {
    let mut add = vec!["add", "--"];
    let changed: Vec<String> = plan
        .changes
        .iter()
        .map(|change| literal(&change.file))
        .chain(lockfile.map(literal))
        .collect();
    add.extend(changed.iter().map(String::as_str));
    let mut remove = vec!["rm", "--quiet", "--"];
    let removed: Vec<String> = plan.removed.iter().map(|file| literal(file)).collect();
    remove.extend(removed.iter().map(String::as_str));
    let staged = committed(root, &add).and_then(|()| {
        if removed.is_empty() {
            Ok(())
        } else {
            committed(root, &remove)
        }
    });
    staged.and_then(|()| committed(root, &["commit", "--quiet", "-m", &plan.message]))
}

fn undo(root: &Path, plan: &Plan, commit: &str) {
    for change in &plan.changes {
        if change.before.is_none() {
            let _ = fs::remove_file(root.join(&change.file));
        }
    }
    let _ = git(root, &["reset", "--hard", "--quiet", commit]);
}

fn literal(path: &str) -> String {
    format!(":(literal){path}")
}

type Updater = (&'static str, &'static [&'static str]);

fn lockfile_updater(workspace: &Workspace) -> Option<Updater> {
    let root = workspace.root.as_path();
    let updater: Updater = match workspace.package_manager {
        PackageManager::Pnpm => ("pnpm-lock.yaml", &["pnpm", "install", "--lockfile-only"]),
        PackageManager::Npm => (
            "package-lock.json",
            &["npm", "install", "--package-lock-only", "--ignore-scripts"],
        ),
        PackageManager::Yarn => (
            "yarn.lock",
            &[
                "yarn",
                "install",
                "--mode=update-lockfile",
                "--no-immutable",
            ],
        ),
        PackageManager::Bun => ("bun.lock", &["bun", "install", "--lockfile-only"]),
        manager @ (PackageManager::Nub | PackageManager::Aube) => {
            let lockfile = manager
                .lockfiles()
                .iter()
                .find(|file| root.join(file).is_file())?;
            if manager == PackageManager::Nub && *lockfile == "yarn.lock" {
                return None;
            }
            let command: &'static [&'static str] = if manager == PackageManager::Nub {
                &["nub", "install", "--lockfile-only"]
            } else {
                &["aube", "install", "--lockfile-only"]
            };
            (*lockfile, command)
        }
    };
    Some(updater)
}

fn updated_lockfile(workspace: &Workspace, plan: &Plan) -> Result<Option<&'static str>, Failed> {
    let root = workspace.root.as_path();
    let Some((lockfile, command)) = lockfile_updater(workspace) else {
        return Ok(None);
    };
    let manifests = plan
        .changes
        .iter()
        .any(|change| change.file.rsplit('/').next() == Some(MANIFEST));
    let classic = lockfile == crate::YARN_LOCK && crate::yarn_classic(root);
    if !manifests || classic || !root.join(lockfile).is_file() {
        return Ok(None);
    }
    let failed = |reason: String| {
        Failed::new(
            "release-failed",
            &format!("couldn't update {lockfile}: {reason}"),
            "Nothing was released: Axle put the repository back as it was. Fix what the package manager printed, then run axle release again.",
        )
    };
    let (program, arguments) = command.split_first().unwrap_or((&"", &[]));
    let found = which::which(program).map_err(|error| failed(format!("{program}: {error}")))?;
    let status = Command::new(found)
        .args(arguments)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .map_err(|error| failed(error.to_string()))?;
    if status.success() {
        Ok(Some(lockfile))
    } else {
        Err(failed(format!(
            "{} exited with {status}",
            command.join(" ")
        )))
    }
}

pub fn add(
    workspace: &Workspace,
    packages: &[(String, String)],
    message: &str,
) -> Result<String, Failed> {
    let root = workspace.root.as_path();
    let known = releasable(workspace)?;
    let mut bumps = BTreeMap::new();
    for (name, bump) in packages {
        if !known.iter().any(|package| &package.name == name) {
            return Err(Failed::new(
                "unknown-package",
                &format!("there is no package named {name} with a version to release"),
                "Name a package from the workspace whose package.json has a version.",
            ));
        }
        let bump: Bump = bump.parse().map_err(|reason: String| {
            Failed::new(
                "change-file-has-a-mistake",
                &format!("{name}={bump}: {reason}"),
                "Write each package as name=patch, name=minor or name=major.",
            )
        })?;
        bumps.insert(name.clone(), bump);
    }
    if bumps.is_empty() || message.trim().is_empty() {
        return Err(Failed::new(
            "change-file-has-a-mistake",
            &"a change needs at least one package and a message",
            "Run axle release add ui=minor --message \"What changed, for the changelog\".",
        ));
    }
    let slug = slug(message);
    let mut file = format!("{CHANGES}/{slug}.md");
    let mut number = 2;
    while root.join(&file).exists() {
        file = format!("{CHANGES}/{slug}-{number}.md");
        number += 1;
    }
    edits::write(
        root,
        &[Change {
            file: file.clone(),
            before: None,
            after: axle_release::change_file(&bumps, message),
        }],
    )?;
    Ok(file)
}

pub(crate) fn releasable(workspace: &Workspace) -> Result<Vec<Releasable>, Failed> {
    let packages: Vec<_> = workspace
        .packages
        .iter()
        .filter(|package| package.kind == PackageKind::Package)
        .collect();
    let mut found = Vec::new();
    for package in &packages {
        let folder = package.path.to_string();
        let folder = if folder == "." { String::new() } else { folder };
        if folder.is_empty() && packages.len() > 1 {
            continue;
        }
        let file = edits::joined(&folder, MANIFEST);
        let text = edits::read(&workspace.root, &file, COMMAND)?.unwrap_or_default();
        let Ok(manifest) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(version) = manifest.get("version").and_then(Value::as_str) else {
            continue;
        };
        let version = version.parse().map_err(|_| {
            Failed::new(
                "release-failed",
                &format!("{file} has the version {version}, which axle release can't bump"),
                "Give it a version as Semantic Versioning describes, such as 1.2.0 or 1.2.0-beta.1.",
            )
        })?;
        let dependencies = RUNTIME
            .iter()
            .filter_map(|section| manifest.get(*section).and_then(Value::as_object))
            .flat_map(|names| names.keys().cloned())
            .collect();
        found.push(Releasable {
            name: package.name.clone(),
            folder,
            version,
            private: manifest.get("private").and_then(Value::as_bool) == Some(true),
            registry: manifest
                .pointer("/publishConfig/registry")
                .and_then(Value::as_str)
                .map(str::to_owned),
            dependencies,
            text,
        });
    }
    Ok(found)
}

pub(crate) fn schemes(
    config: &Config,
    releasable: &[Releasable],
) -> Result<(Vec<Scheme>, Vec<usize>), Failed> {
    let release = &config.release;
    let fixed = release.mode == ReleaseMode::Fixed;
    let mut schemes = vec![Scheme {
        name: String::new(),
        fixed,
        versions: release.versions,
        tag: release.tag.clone().unwrap_or_else(|| {
            if fixed {
                format!("v{VERSION}")
            } else {
                format!("{NAME}@{VERSION}")
            }
        }),
        changelog: release.changelog,
        also_update: release.also_update.clone(),
    }];
    let mut member = vec![0; releasable.len()];
    for group in &release.groups {
        let index = schemes.len();
        if group.name.trim().is_empty() || schemes.iter().any(|scheme| scheme.name == group.name) {
            return Err(unsettled(
                &format!("more than one release group is named '{}'", group.name),
                "Give each of the [[release.groups]] in axle.toml a name of its own.",
            ));
        }
        for pattern in &group.packages {
            assign(group, pattern, index, releasable, &schemes, &mut member)?;
        }
        schemes.push(Scheme {
            name: group.name.clone(),
            fixed: group.mode.unwrap_or(release.mode) == ReleaseMode::Fixed,
            versions: group.versions.unwrap_or(release.versions),
            tag: group
                .tag
                .clone()
                .unwrap_or_else(|| format!("{NAME}@{VERSION}")),
            changelog: group.changelog.unwrap_or(release.changelog),
            also_update: group.also_update.clone(),
        });
    }
    distinct(&schemes, releasable, &member)?;
    Ok((schemes, member))
}

fn assign(
    group: &ReleaseGroup,
    pattern: &str,
    index: usize,
    releasable: &[Releasable],
    schemes: &[Scheme],
    member: &mut [usize],
) -> Result<(), Failed> {
    let matcher = GlobBuilder::new(pattern)
        .build()
        .map_err(|error| {
            unsettled(
                &format!(
                    "{pattern}, in the release group {}, isn't a glob: {}",
                    group.name,
                    error.kind()
                ),
                "Name each package, or write a glob such as @acme/sdk-*.",
            )
        })?
        .compile_matcher();
    let mut any = false;
    for (position, package) in releasable.iter().enumerate() {
        if !matcher.is_match(&package.name) {
            continue;
        }
        any = true;
        let Some(slot) = member.get_mut(position) else {
            continue;
        };
        if *slot != 0 && *slot != index {
            let other = schemes.get(*slot).map_or("", |scheme| scheme.name.as_str());
            return Err(Failed::new(
                "package-in-two-release-groups",
                &format!(
                    "{} is in the release groups {other} and {}",
                    package.name, group.name
                ),
                "A package can be in only one release group. Take it out of the packages of one of them under [[release.groups]] in axle.toml.",
            ));
        }
        *slot = index;
    }
    if !any {
        return Err(unsettled(
            &format!(
                "{pattern}, in the release group {}, matches no package with a version",
                group.name
            ),
            "Fix the name or glob, or take it out of the group's packages.",
        ));
    }
    Ok(())
}

fn distinct(schemes: &[Scheme], releasable: &[Releasable], member: &[usize]) -> Result<(), Failed> {
    let mut owners: BTreeMap<String, String> = BTreeMap::new();
    for (index, scheme) in schemes.iter().enumerate() {
        if !scheme.tag.contains(VERSION) {
            return Err(unsettled(
                &format!("the tag format {} has no {VERSION}", scheme.tag),
                "Put {version} in it, such as {name}@{version}.",
            ));
        }
        let members = releasable
            .iter()
            .zip(member)
            .filter(|(_, group)| **group == index);
        let formats: Vec<(String, String)> = if scheme.fixed {
            let owner = if scheme.name.is_empty() {
                "the repository".to_owned()
            } else {
                format!("the release group {}", scheme.name)
            };
            members
                .take(1)
                .map(|_| (scheme.format(""), owner.clone()))
                .collect()
        } else {
            members
                .map(|(package, _)| (scheme.format(&package.name), package.name.clone()))
                .collect()
        };
        for (format, owner) in formats {
            if let Some(other) = owners.insert(format.clone(), owner.clone()) {
                return Err(unsettled(
                    &format!(
                        "{other} and {owner} would both be tagged {}",
                        format.replace(VERSION, "1.0.0")
                    ),
                    "Give the release group a tag format of its own under [[release.groups]] in axle.toml, such as tag = \"{name}-v{version}\".",
                ));
            }
        }
    }
    Ok(())
}

fn chosen(schemes: &[Scheme], name: &str) -> Result<usize, Failed> {
    let names: Vec<&str> = schemes
        .iter()
        .skip(1)
        .map(|scheme| scheme.name.as_str())
        .collect();
    names
        .iter()
        .position(|found| *found == name)
        .map(|position| position + 1)
        .ok_or_else(|| {
            Failed::new(
                "invalid-value",
                &format!("'{name}' isn't a value for --group"),
                if names.is_empty() {
                    "axle.toml has no [[release.groups]]. Add one, or release without --group."
                        .to_owned()
                } else {
                    format!(
                        "Use one of the release groups in axle.toml: {}.",
                        names.join(", ")
                    )
                },
            )
        })
}

fn unsettled(message: &str, hint: &str) -> Failed {
    Failed::new("release-settings-have-a-mistake", &message, hint)
}

fn find<'a>(releasable: &'a [Releasable], name: &str) -> Option<&'a Releasable> {
    releasable.iter().find(|package| package.name == name)
}

fn pathspec(package: &Releasable) -> String {
    literal(if package.folder.is_empty() {
        "."
    } else {
        &package.folder
    })
}

fn commits(
    root: &Path,
    packages: &[Package],
    releasable: &[Releasable],
    schemes: &[Scheme],
    groups: &[Group],
) -> Result<BTreeMap<Unit, Vec<Entry>>, Failed> {
    let mut wanted = BTreeMap::new();
    for ((index, scheme), group) in schemes.iter().enumerate().zip(groups) {
        if scheme.versions != VersionSource::Commits || !group.chosen {
            continue;
        }
        let members: Vec<(&Package, &Releasable)> = packages
            .iter()
            .zip(releasable)
            .filter(|(package, _)| package.group == index)
            .collect();
        if members.is_empty() {
            continue;
        }
        if scheme.fixed {
            let paths: Vec<String> = if index == 0 {
                std::iter::once(literal("."))
                    .chain(
                        packages
                            .iter()
                            .zip(releasable)
                            .filter(|(package, found)| {
                                package.group != 0 && !found.folder.is_empty()
                            })
                            .map(|(_, found)| format!(":(exclude,literal){}", found.folder)),
                    )
                    .collect()
            } else {
                members.iter().map(|(_, found)| pathspec(found)).collect()
            };
            let since = last_tag(root, &scheme.format(""))?;
            wanted.insert(Unit::Group(index), logged(root, since.as_deref(), &paths)?);
        } else {
            for (package, found) in members {
                let since = last_tag(root, &scheme.format(&package.name))?;
                wanted.insert(
                    package.unit(groups),
                    logged(root, since.as_deref(), &[pathspec(found)])?,
                );
            }
        }
    }
    Ok(wanted)
}

fn last_tag(root: &Path, format: &str) -> Result<Option<String>, Failed> {
    let (prefix, suffix) = format.split_once(VERSION).unwrap_or((format, ""));
    let pattern = format!("{prefix}*{suffix}");
    let listed = git(root, &["tag", "--list", "--end-of-options", &pattern])?;
    Ok(String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter_map(|tag| {
            let version: Version = tag
                .strip_prefix(prefix)?
                .strip_suffix(suffix)?
                .parse()
                .ok()?;
            Some((version, tag.to_owned()))
        })
        .max()
        .map(|(_, tag)| tag))
}

fn logged(root: &Path, since: Option<&str>, paths: &[String]) -> Result<Vec<Entry>, Failed> {
    let range = since.map_or_else(|| "HEAD".to_owned(), |tag| format!("{tag}..HEAD"));
    let mut arguments = vec!["log", "--format=%B%x00", "--end-of-options", &range, "--"];
    arguments.extend(paths.iter().map(String::as_str));
    let output = git(root, &arguments)?;
    if !output.status.success() {
        return Err(Failed::new(
            "release-failed",
            &format!(
                "couldn't read the history: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
            "axle release needs a Git repository with at least one commit.",
        ));
    }
    let mut entries: Vec<Entry> = String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter_map(|message| axle_release::commit(message.trim()))
        .collect();
    entries.reverse();
    Ok(entries)
}

type Gathered = (BTreeMap<Unit, Vec<Entry>>, Vec<String>, Vec<Change>);

fn changes(
    root: &Path,
    packages: &[Package],
    schemes: &[Scheme],
    groups: &[Group],
) -> Result<Gathered, Failed> {
    if !schemes
        .iter()
        .any(|scheme| scheme.versions == VersionSource::Changes)
    {
        return Ok(Gathered::default());
    }
    let mut wanted: BTreeMap<Unit, Vec<Entry>> = BTreeMap::new();
    let mut removed = Vec::new();
    let mut rewritten = Vec::new();
    for file in change_files(root)? {
        let text = edits::read(root, &file, COMMAND)?.unwrap_or_default();
        let change = axle_release::change(&text).map_err(|reason| mistaken(&file, &reason))?;
        let (taken, left) = sorted(&file, &change.packages, packages, schemes, groups)?;
        if taken.is_empty() {
            continue;
        }
        for (unit, bump) in taken {
            wanted.entry(unit).or_default().push(Entry {
                bump,
                kind: Kind::of(bump),
                text: change.text.clone(),
            });
        }
        if left.is_empty() {
            removed.push(file);
        } else {
            rewritten.push(Change {
                after: axle_release::change_file(&left, &change.text),
                file,
                before: Some(text),
            });
        }
    }
    Ok((wanted, removed, rewritten))
}

fn change_files(root: &Path) -> Result<Vec<String>, Failed> {
    let mut files: Vec<String> = match fs::read_dir(root.join(CHANGES)) {
        Ok(entries) => entries
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| {
                Path::new(name)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
                    && !name.eq_ignore_ascii_case(README)
            })
            .map(|name| format!("{CHANGES}/{name}"))
            .collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(edits::unreadable(CHANGES, &error, COMMAND)),
    };
    files.sort();
    Ok(files)
}

type Sorted = (BTreeMap<Unit, Bump>, BTreeMap<String, Bump>);

fn sorted(
    file: &str,
    named: &BTreeMap<String, Bump>,
    packages: &[Package],
    schemes: &[Scheme],
    groups: &[Group],
) -> Result<Sorted, Failed> {
    let mut taken: BTreeMap<Unit, Bump> = BTreeMap::new();
    let mut left = BTreeMap::new();
    for (name, bump) in named {
        let package = packages
            .iter()
            .find(|package| &package.name == name)
            .ok_or_else(|| {
                mistaken(
                    file,
                    &format!("{name} isn't a package with a version to release"),
                )
            })?;
        let (Some(scheme), Some(group)) = (schemes.get(package.group), groups.get(package.group))
        else {
            continue;
        };
        if scheme.versions != VersionSource::Changes {
            return Err(Failed::new(
                "change-file-has-a-mistake",
                &format!("{file} names {name}, whose versions come from commits"),
                format!(
                    "Take {name} out of {file}: its release group, or [release] in axle.toml, has versions = \"commits\"."
                ),
            ));
        }
        if !group.chosen {
            left.insert(name.clone(), *bump);
            continue;
        }
        let slot = taken.entry(package.unit(groups)).or_insert(*bump);
        *slot = (*slot).max(*bump);
    }
    Ok((taken, left))
}

fn manifest(
    folder: &str,
    text: &str,
    to: Option<&Version>,
    versions: &BTreeMap<&str, &Version>,
) -> Result<Option<Change>, Failed> {
    let file = edits::joined(folder, MANIFEST);
    let root = CstRootNode::parse(text, &ParseOptions::default())
        .map_err(|error| broken(&file, &error.kind().to_string()))?;
    let top = root
        .object_value()
        .ok_or_else(|| broken(&file, "the file must hold one object"))?;
    if let Some(to) = to
        && let Some(version) = top.get("version")
    {
        version.set_value(CstInputValue::String(to.to_string()));
    }
    for section in DEPENDENCY_FIELDS {
        if let Some(listed) = top
            .get(section)
            .and_then(|property| property.value())
            .and_then(|value| value.as_object())
        {
            ranges(&listed, versions);
        }
    }
    let after = root.to_string();
    Ok((after != text).then(|| Change {
        file,
        before: Some(text.to_owned()),
        after,
    }))
}

fn ranges(listed: &CstObject, versions: &BTreeMap<&str, &Version>) {
    for property in listed.properties() {
        let Some(name) = property.name().and_then(|name| name.decoded_value().ok()) else {
            continue;
        };
        let Some(version) = versions.get(name.as_str()) else {
            continue;
        };
        let range = property
            .value()
            .and_then(|value| value.as_string_lit())
            .and_then(|value| value.decoded_value().ok());
        if let Some(updated) = range.and_then(|range| axle_release::ranged(&range, version)) {
            property.set_value(CstInputValue::String(updated));
        }
    }
}

fn also_updated(root: &Path, file: &str, from: &Version, to: &Version) -> Result<Change, Failed> {
    let before = edits::read(root, file, COMMAND)?.ok_or_else(|| {
        Failed::new(
            "could-not-read",
            &format!("couldn't read {file}, which alsoUpdate lists"),
            "Fix the path under alsoUpdate in axle.toml, relative to the repository's root.",
        )
    })?;
    let after = axle_release::replaced(&before, from, to);
    if after == before {
        return Err(Failed::new(
            "release-failed",
            &format!("{file} has no line with version and {from} to update"),
            "alsoUpdate changes the lines that mention version and have the current version. Set the file to the same version as the packages, or take it out of alsoUpdate.",
        ));
    }
    Ok(Change {
        file: file.to_owned(),
        before: Some(before),
        after,
    })
}

fn lock_updated(
    root: &Path,
    file: &str,
    from: &Version,
    to: &Version,
) -> Result<Option<Change>, Failed> {
    let Some(folder) = file.strip_suffix(CARGO_MANIFEST) else {
        return Ok(None);
    };
    if !(folder.is_empty() || folder.ends_with('/')) {
        return Ok(None);
    }
    let lock = format!("{folder}{CARGO_LOCK}");
    let Some(before) = edits::read(root, &lock, COMMAND)? else {
        return Ok(None);
    };
    let after = axle_release::locked(&before, from, to);
    Ok((after != before).then_some(Change {
        file: lock,
        before: Some(before),
        after,
    }))
}

fn changelog(
    root: &Path,
    file: &str,
    planned: &Planned,
    today: &str,
) -> Result<(Change, String), Failed> {
    let before = edits::read(root, file, COMMAND)?;
    let section = if planned.to.is_pre_release() {
        axle_release::changelog(planned, today)
    } else {
        let entries =
            axle_release::collected(before.as_deref().unwrap_or_default(), &planned.entries);
        axle_release::changelog(
            &Planned {
                entries,
                ..planned.clone()
            },
            today,
        )
    };
    let after = axle_release::prepended(before.as_deref(), &section);
    Ok((
        Change {
            file: file.to_owned(),
            before,
            after,
        },
        section,
    ))
}

fn slug(message: &str) -> String {
    let words: Vec<String> = message
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(6)
        .map(str::to_ascii_lowercase)
        .collect();
    if words.is_empty() {
        "change".to_owned()
    } else {
        words.join("-")
    }
}

fn mistaken(file: &str, reason: &str) -> Failed {
    Failed::new(
        "change-file-has-a-mistake",
        &format!("{file} has a mistake: {reason}"),
        "A change file starts with ---, a line such as \"ui\": minor for each package, and ---, then says what changed.",
    )
}

fn broken(file: &str, reason: &str) -> Failed {
    edits::mistaken(file, reason, "axle release")
}

fn committed(root: &Path, arguments: &[&str]) -> Result<(), Failed> {
    let output = git(root, arguments)?;
    if output.status.success() {
        return Ok(());
    }
    Err(Failed::new(
        "release-failed",
        &format!(
            "git {} failed: {}",
            arguments.first().copied().unwrap_or_default(),
            String::from_utf8_lossy(&output.stderr).trim()
        ),
        "Nothing was released: Axle put the repository back as it was. Fix what Git said, then run axle release again.",
    ))
}

pub(crate) fn released_at_head(root: &Path) -> Result<BTreeSet<String>, Failed> {
    let output = git(root, &["tag", "--points-at", "HEAD"])?;
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_owned)
        .collect())
}
