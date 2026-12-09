pub mod closest;
mod error;
pub mod json;
mod manifest;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use axle_globwalk::{Search, Unreadable};
use serde::Serialize;

pub use axle_package_manager::{IgnoredLockfiles, PackageManager};
pub use axle_paths::RelativePath;
pub use error::Error;

use manifest::{Manifest, PnpmWorkspace};

#[derive(Debug)]
pub struct Workspace {
    pub root: PathBuf,
    pub kind: Kind,
    pub root_scripts: Vec<String>,
    pub root_ranges: Vec<(String, String)>,
    pub patterns: Vec<String>,
    pub package_manager: PackageManager,
    pub packages: Vec<Package>,
    pub plugin_lockfiles: Vec<PluginLockfile>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginLockfile {
    pub plugin: String,
    pub file: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Monorepo,
    SinglePackage,
}

#[derive(Debug)]
pub struct Package {
    pub name: String,
    pub path: RelativePath,
    pub kind: PackageKind,
    pub scripts: Vec<String>,
    pub dependencies: Vec<String>,
    pub tags: Vec<String>,
    pub ranges: Vec<(String, String)>,
    pub resolved: Vec<String>,
    pub plugin: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageKind {
    Package,
    Project,
    Plugin,
}

#[derive(Debug, Default)]
pub struct Links {
    pub file: String,
    pub tags: Vec<String>,
    pub dependencies: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Warning {
    IgnoredLockfiles(IgnoredLockfiles),
    UnmatchedGlob { file: &'static str, pattern: String },
    UnreadableFolder(Unreadable),
}

#[derive(Debug)]
pub struct Folders<'a>(HashMap<&'a str, usize>);

impl Package {
    #[must_use]
    pub fn file(&self) -> String {
        self.path.join(match self.kind {
            PackageKind::Package => manifest::FILE,
            PackageKind::Project | PackageKind::Plugin => CONFIG,
        })
    }
}

impl Workspace {
    #[must_use]
    pub fn folders(&self) -> Folders<'_> {
        Folders(
            self.packages
                .iter()
                .enumerate()
                .map(|(position, package)| (axle_paths::prefix(package.path.as_str()), position))
                .collect(),
        )
    }

    #[must_use]
    pub fn positions(&self) -> HashMap<&str, usize> {
        self.packages
            .iter()
            .enumerate()
            .map(|(position, package)| (package.name.as_str(), position))
            .collect()
    }

    #[must_use]
    pub fn dependencies(&self) -> Vec<Vec<usize>> {
        let positions = self.positions();
        self.packages
            .iter()
            .map(|package| {
                package
                    .dependencies
                    .iter()
                    .filter_map(|name| positions.get(name.as_str()).copied())
                    .collect()
            })
            .collect()
    }

    pub fn add_projects(&mut self, projects: Vec<Package>) -> Result<(), Error> {
        for project in projects {
            if let Some(existing) = self
                .packages
                .iter()
                .find(|package| package.name == project.name)
            {
                return Err(Error::DuplicateName {
                    name: project.name,
                    first: existing.file(),
                    second: project.path.join(CONFIG),
                });
            }
            self.packages.push(project);
        }
        Ok(())
    }

    pub fn link(&mut self, links: impl Fn(&Package) -> Option<Links>) -> Result<(), Error> {
        let found: Vec<Option<Links>> = self.packages.iter().map(links).collect();
        let names: HashSet<String> = self
            .packages
            .iter()
            .map(|package| package.name.clone())
            .collect();
        for (package, links) in self.packages.iter_mut().zip(found) {
            let Some(links) = links else {
                continue;
            };
            package.tags = links.tags;
            for entry in &links.dependencies {
                let (removed, name) = entry
                    .strip_prefix('!')
                    .map_or((false, entry.as_str()), |name| (true, name));
                if !names.contains(name) {
                    return Err(Error::UnknownDependency {
                        name: name.to_owned(),
                        file: links.file,
                        closest: closest::to(name, names.iter().map(String::as_str)),
                    });
                }
                if removed {
                    package.dependencies.retain(|dependency| dependency != name);
                } else if name != package.name
                    && !package
                        .dependencies
                        .iter()
                        .any(|dependency| dependency == name)
                {
                    package.dependencies.push(name.to_owned());
                }
            }
        }
        Ok(())
    }
}

impl Folders<'_> {
    #[must_use]
    pub fn owner(&self, file: &str) -> Option<usize> {
        let mut folder = file;
        loop {
            folder = folder.rfind('/').map_or("", |end| &folder[..end]);
            if let Some(&position) = self.0.get(folder) {
                return Some(position);
            }
            if folder.is_empty() {
                return None;
            }
        }
    }
}

impl Warning {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::IgnoredLockfiles(_) => "several-lockfiles",
            Self::UnmatchedGlob { .. } => "pattern-matches-nothing",
            Self::UnreadableFolder(_) => "folder-could-not-be-read",
        }
    }

    #[must_use]
    pub const fn hint(&self) -> &'static str {
        match self {
            Self::IgnoredLockfiles(_) => "Delete the lockfiles of package managers you don't use.",
            Self::UnmatchedGlob { .. } => {
                "Fix or remove the pattern, or leave it if the folder will get packages later."
            }
            Self::UnreadableFolder(_) => {
                "Fix the folder's permissions, or narrow the workspace patterns so they don't reach it."
            }
        }
    }
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IgnoredLockfiles(ignored) => ignored.fmt(f),
            Self::UnmatchedGlob { file, pattern } => write!(
                f,
                "the pattern \"{pattern}\" in {file} doesn't match any folder with a package.json, so it adds no packages"
            ),
            Self::UnreadableFolder(Unreadable { folder, reason }) => write!(
                f,
                "Axle couldn't look inside {folder}, so packages in it are missing from the list: {reason}"
            ),
        }
    }
}

struct Root {
    folder: PathBuf,
    manifest: Option<Manifest>,
    globs: Option<Globs>,
}

struct Globs {
    file: &'static str,
    patterns: Vec<String>,
    fallback: PackageManager,
}

const WORKSPACE_FILES: [(&str, PackageManager); 2] = [
    ("aube-workspace.yaml", PackageManager::Aube),
    ("pnpm-workspace.yaml", PackageManager::Pnpm),
];
const CONFIG: &str = "axle.toml";

pub fn discover(start: &Path) -> Result<Workspace, Error> {
    let start = axle_paths::absolute(start).map_err(|error| Error::Read {
        file: Some(start.display().to_string()),
        reason: error.to_string(),
    })?;
    let Root {
        folder: root,
        manifest,
        globs,
    } = find_root(&start)?;
    let mut warnings = Vec::new();
    let declared = manifest
        .as_ref()
        .map_or_else(Vec::new, Manifest::declared_package_managers);
    let fallback = globs
        .as_ref()
        .map_or(PackageManager::Npm, |globs| globs.fallback);
    let (package_manager, ignored) = PackageManager::detect(&root, &declared, fallback);
    warnings.extend(ignored.map(Warning::IgnoredLockfiles));
    let root_scripts = manifest
        .as_ref()
        .map_or_else(Vec::new, Manifest::script_names);
    let root_ranges = manifest.as_ref().map_or_else(Vec::new, Manifest::ranges);
    let globs = match (globs, manifest) {
        (Some(globs), None) => globs,
        (Some(globs), Some(_)) if globs.file == manifest::FILE || !globs.patterns.is_empty() => {
            globs
        }
        (_, manifest) => {
            return Ok(Workspace {
                packages: vec![single(&root, manifest, &root_scripts, &root_ranges)],
                root,
                kind: Kind::SinglePackage,
                root_scripts,
                root_ranges,
                patterns: Vec::new(),
                package_manager,
                plugin_lockfiles: Vec::new(),
                warnings,
            });
        }
    };
    let packages = members(&root, &globs, &mut warnings)?;
    Ok(Workspace {
        root,
        kind: Kind::Monorepo,
        root_scripts,
        root_ranges,
        package_manager,
        packages,
        patterns: globs.patterns,
        plugin_lockfiles: Vec::new(),
        warnings,
    })
}

fn literal_base(pattern: &str) -> PathBuf {
    pattern
        .trim_start_matches("./")
        .split('/')
        .take_while(|part| !part.contains(['*', '?', '[', '{']))
        .collect()
}

const OTHER_PROJECTS: [&str; 8] = [
    "Cargo.toml",
    "go.mod",
    "pyproject.toml",
    "build.gradle",
    "build.gradle.kts",
    "pom.xml",
    "axle.toml",
    "global.json",
];

fn holds_other_projects(base: &Path) -> bool {
    fs::read_dir(base).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let folder = entry.path();
            OTHER_PROJECTS
                .iter()
                .any(|file| folder.join(file).is_file())
                || fs::read_dir(&folder).is_ok_and(|inside| {
                    inside.flatten().any(|file| {
                        file.path()
                            .extension()
                            .is_some_and(|extension| extension == "csproj" || extension == "fsproj")
                    })
                })
        })
    })
}

fn members(root: &Path, globs: &Globs, warnings: &mut Vec<Warning>) -> Result<Vec<Package>, Error> {
    let search = Search {
        patterns: &globs.patterns,
        marker: manifest::FILE,
    };
    let found = axle_globwalk::walk(root, &search, |path, folder| {
        manifest::read_json::<Manifest>(path, &folder.join(manifest::FILE))
    })
    .map_err(|error| match error {
        axle_globwalk::Error::InvalidPattern { pattern, reason } => Error::InvalidGlob {
            file: globs.file,
            pattern,
            reason,
        },
        axle_globwalk::Error::TooComplex { reason } => Error::TooComplex {
            file: globs.file,
            reason,
        },
    })?;
    if !found.folders.is_empty() {
        warnings.extend(
            found
                .unmatched
                .into_iter()
                .filter(|pattern| {
                    let base = root.join(literal_base(pattern));
                    base.is_dir() && !holds_other_projects(&base)
                })
                .map(|pattern| Warning::UnmatchedGlob {
                    file: globs.file,
                    pattern,
                }),
        );
    }
    warnings.extend(found.unreadable.into_iter().map(Warning::UnreadableFolder));
    let manifests = found
        .folders
        .into_iter()
        .map(|(path, manifest)| manifest.map(|manifest| (path, manifest)))
        .collect::<Result<Vec<_>, _>>()?;
    resolve(&manifests)
}

fn single(
    root: &Path,
    manifest: Option<Manifest>,
    scripts: &[String],
    ranges: &[(String, String)],
) -> Package {
    Package {
        name: manifest
            .and_then(|manifest| manifest.name)
            .or_else(|| Some(root.file_name()?.to_string_lossy().into_owned()))
            .unwrap_or_else(|| ".".to_owned()),
        path: RelativePath::root(),
        kind: PackageKind::Package,
        scripts: scripts.to_vec(),
        dependencies: Vec::new(),
        tags: Vec::new(),
        ranges: ranges.to_vec(),
        resolved: Vec::new(),
        plugin: None,
    }
}

fn shown(depth: usize, file: &str) -> String {
    format!("{}{file}", "../".repeat(depth))
}

fn find_root(start: &Path) -> Result<Root, Error> {
    let mut nearest = None;
    let mut configured = None;
    let mut inside_git = true;
    for (depth, folder) in start.ancestors().enumerate() {
        if inside_git && folder.join(CONFIG).is_file() {
            configured = Some(depth);
        }
        inside_git &= !folder.join(".git").exists();
        let manifest_path = folder.join(manifest::FILE);
        let root_manifest = if manifest_path.is_file() {
            Some(manifest::read_json::<Manifest>(
                &manifest_path,
                &shown(depth, manifest::FILE),
            )?)
        } else {
            None
        };
        for (file, fallback) in WORKSPACE_FILES {
            let path = folder.join(file);
            if path.is_file() {
                let workspace = manifest::read_yaml::<PnpmWorkspace>(&path, &shown(depth, file))?;
                return Ok(Root {
                    folder: folder.to_path_buf(),
                    manifest: root_manifest,
                    globs: Some(Globs {
                        file,
                        patterns: workspace.packages,
                        fallback,
                    }),
                });
            }
        }
        let Some(mut found) = root_manifest else {
            continue;
        };
        if let Some(workspaces) = found.workspaces.take() {
            return Ok(Root {
                folder: folder.to_path_buf(),
                manifest: Some(found),
                globs: Some(Globs {
                    file: manifest::FILE,
                    patterns: workspaces,
                    fallback: PackageManager::Npm,
                }),
            });
        }
        nearest.get_or_insert((
            depth,
            Root {
                folder: folder.to_path_buf(),
                manifest: Some(found),
                globs: None,
            },
        ));
    }
    match (nearest, configured) {
        (Some((depth, root)), configured) if configured.is_none_or(|above| above <= depth) => {
            Ok(root)
        }
        (_, Some(depth)) => {
            let folder = start.ancestors().nth(depth).unwrap_or(start);
            let manifest = folder.join(manifest::FILE);
            Ok(Root {
                folder: folder.to_path_buf(),
                manifest: manifest
                    .is_file()
                    .then(|| {
                        manifest::read_json::<Manifest>(&manifest, &shown(depth, manifest::FILE))
                    })
                    .transpose()?,
                globs: None,
            })
        }
        _ => Err(Error::NoRepository {
            start: start.to_path_buf(),
        }),
    }
}

fn resolve(found: &[(RelativePath, Manifest)]) -> Result<Vec<Package>, Error> {
    let mut owners: HashMap<&str, &RelativePath> = HashMap::new();
    let mut named = Vec::with_capacity(found.len());
    for (path, manifest) in found {
        let Some(name) = manifest.name.as_deref() else {
            return Err(Error::MissingName {
                file: path.join(manifest::FILE),
            });
        };
        if let Some(first) = owners.insert(name, path) {
            return Err(Error::DuplicateName {
                name: name.to_owned(),
                first: first.join(manifest::FILE),
                second: path.join(manifest::FILE),
            });
        }
        named.push((name, path, manifest));
    }
    Ok(named
        .into_iter()
        .map(|(name, path, manifest)| {
            let mut seen = HashSet::new();
            let dependencies = [
                &manifest.dependencies,
                &manifest.dev_dependencies,
                &manifest.optional_dependencies,
                &manifest.peer_dependencies,
            ]
            .into_iter()
            .flat_map(serde_json::Map::keys)
            .filter(|dependency| {
                dependency.as_str() != name
                    && owners.contains_key(dependency.as_str())
                    && seen.insert(*dependency)
            })
            .cloned()
            .collect();
            Package {
                name: name.to_owned(),
                path: path.clone(),
                kind: PackageKind::Package,
                scripts: manifest.script_names(),
                dependencies,
                tags: Vec::new(),
                ranges: manifest.ranges(),
                resolved: Vec::new(),
                plugin: None,
            }
        })
        .collect())
}
