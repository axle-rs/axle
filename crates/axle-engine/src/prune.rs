use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use axle_lockfiles::Importer;
use axle_prune::Manifest;
use axle_repository::{Kind, PackageKind, RelativePath, Workspace};

use crate::Failed;
use crate::compare::importers;

pub(crate) const INSTALL_FILES: [&str; 9] = [
    "package.json",
    "pnpm-workspace.yaml",
    "aube-workspace.yaml",
    "nub.jsonc",
    ".pnpmfile.cjs",
    ".npmrc",
    ".yarnrc",
    ".yarnrc.yml",
    "bunfig.toml",
];

#[derive(Debug)]
pub struct Pruned {
    pub packages: Vec<String>,
    pub files: usize,
}

pub fn prune(
    workspace: &Workspace,
    names: &[String],
    out: &Path,
    docker: bool,
    production: bool,
) -> Result<Pruned, Failed> {
    let manifests = if production {
        manifests(workspace)?
    } else {
        BTreeMap::new()
    };
    let kept = kept(workspace, names, &manifests)?;
    let (root, target) = places(workspace, out)?;
    let created = created(&target, out)?;
    let files = files(workspace, &root, &kept)?;
    let lockfile = lockfile(workspace, &kept, production.then_some(&manifests))?;
    let mut replaced: BTreeMap<String, String> = manifests
        .into_iter()
        .filter(|(path, _)| files.contains(path))
        .map(|(path, manifest)| (path, manifest.text))
        .collect();
    replaced.extend(lockfile);
    let copy = Copy {
        root: &workspace.root,
        files: &files,
        replaced: &replaced,
        shown: out,
    };
    let written = if docker {
        copy.write(&target, "json", true)
            .and_then(|()| copy.write(&target, "full", false))
    } else {
        copy.write(&target, "", false)
    };
    if written.is_err() {
        clean_up(created.as_deref(), &target);
    }
    written?;
    Ok(Pruned {
        packages: kept
            .iter()
            .map(|&position| workspace.packages[position].name.clone())
            .collect(),
        files: files.len(),
    })
}

fn places(workspace: &Workspace, out: &Path) -> Result<(PathBuf, PathBuf), Failed> {
    let places = fs::canonicalize(&workspace.root)
        .ok()
        .zip(resolved(out))
        .filter(|(root, target)| {
            !root.starts_with(target)
                && target.strip_prefix(root).map_or(true, |inner| {
                    !inner
                        .components()
                        .any(|part| axle_paths::may_open_git(&part.as_os_str().to_string_lossy()))
                })
        });
    let Some((root, target)) = places else {
        return Err(Failed::new(
            "prune-failed",
            &format!("{} can't hold the pruned copy", out.display()),
            "Give a folder that isn't the repository, a folder around it or inside .git, such as out.",
        ));
    };
    Ok((root, target))
}

fn files(
    workspace: &Workspace,
    root: &Path,
    kept: &BTreeSet<usize>,
) -> Result<Vec<String>, Failed> {
    let folders = workspace.folders();
    let settings = settings(workspace)?;
    let listed = axle_hash::files(&workspace.root).map_err(Failed::from)?;
    let listed: BTreeSet<&str> = listed
        .entries()
        .iter()
        .map(|(path, _)| path.as_str())
        .collect();
    let files: Vec<String> = listed
        .iter()
        .filter(|path| match folders.owner(path) {
            Some(position) => kept.contains(&position),
            None => {
                shared(path)
                    || settings.iter().any(|kept| {
                        path.strip_prefix(kept.as_str())
                            .is_some_and(|rest| rest.is_empty() || kept.ends_with('/'))
                    })
            }
        })
        .filter(|path| copied(root, path, &listed))
        .map(|path| (*path).to_owned())
        .collect();
    Ok(files)
}

fn settings(workspace: &Workspace) -> Result<Vec<String>, Failed> {
    let root = axle_config::read_root(&workspace.root)?;
    let inside = |path: &Path| {
        let top = axle_paths::absolute(&workspace.root).ok()?;
        let found = axle_paths::absolute(&workspace.root.join(path)).ok()?;
        let relative = RelativePath::new(found.strip_prefix(top).ok()?);
        (!relative.as_str().is_empty()).then(|| relative.as_str().to_owned())
    };
    let presets = root
        .files()
        .into_iter()
        .filter_map(|file| inside(Path::new(file)));
    let plugins = root
        .plugins()
        .into_iter()
        .filter_map(|plugin| match axle_plugin::Source::parse(&plugin.source) {
            axle_plugin::Source::Folder(folder) => {
                inside(Path::new(&folder)).map(|folder| format!("{folder}/"))
            }
            axle_plugin::Source::Remote(_) => None,
        });
    Ok(presets.chain(plugins).collect())
}

fn clean_up(created: Option<&Path>, target: &Path) {
    if let Some(folder) = created {
        let _ = fs::remove_dir_all(folder);
    } else if let Ok(entries) = fs::read_dir(target) {
        for entry in entries.flatten() {
            let path = entry.path();
            let _ = if path.is_dir() {
                fs::remove_dir_all(path)
            } else {
                fs::remove_file(path)
            };
        }
    }
}

fn manifest(folder: &str) -> String {
    match axle_paths::prefix(folder) {
        "" => "package.json".to_owned(),
        folder => format!("{folder}/package.json"),
    }
}

fn manifests(workspace: &Workspace) -> Result<BTreeMap<String, Manifest>, Failed> {
    let folders = workspace
        .packages
        .iter()
        .filter(|package| package.kind == PackageKind::Package)
        .map(|package| package.path.as_str());
    let mut manifests = BTreeMap::new();
    for path in folders.chain(["."]).map(manifest) {
        let Ok(text) = fs::read_to_string(workspace.root.join(&path)) else {
            continue;
        };
        let found = axle_prune::production_manifest(&text).map_err(|error| {
            Failed::new(
                "prune-failed",
                &format!("couldn't leave devDependencies out of {path}: {error}"),
                "Fix the file so that it holds one JSON object, then run axle prune again.",
            )
        })?;
        manifests.insert(path, found);
    }
    Ok(manifests)
}

fn installed<'a>(
    manifests: &'a BTreeMap<String, Manifest>,
    folder: &str,
) -> impl Fn(&str) -> bool + 'a {
    let dev = manifests.get(&manifest(folder)).map(|found| &found.dev);
    move |name| dev.is_none_or(|dev| !dev.contains(name))
}

fn kept(
    workspace: &Workspace,
    names: &[String],
    manifests: &BTreeMap<String, Manifest>,
) -> Result<BTreeSet<usize>, Failed> {
    let dependencies = workspace.dependencies();
    let positions = workspace.positions();
    let mut kept = BTreeSet::new();
    let mut pending = names
        .iter()
        .map(|name| axle_task_graph::package(workspace, name))
        .collect::<Result<Vec<usize>, _>>()
        .map_err(Failed::from)?;
    while let Some(position) = pending.pop() {
        if kept.insert(position) {
            let package = &workspace.packages[position];
            let installed = installed(manifests, package.path.as_str());
            pending.extend(
                dependencies[position]
                    .iter()
                    .filter(|&&dependency| installed(&workspace.packages[dependency].name)),
            );
            pending.extend(
                package
                    .ranges
                    .iter()
                    .filter(|(name, _)| installed(name))
                    .filter_map(|(name, _)| positions.get(name.as_str())),
            );
        }
    }
    Ok(kept)
}

fn resolved(out: &Path) -> Option<PathBuf> {
    let mut existing = axle_paths::absolute(out).ok()?;
    let mut rest = Vec::new();
    while fs::symlink_metadata(&existing).is_err() {
        rest.push(existing.file_name()?.to_owned());
        existing.pop();
    }
    let mut resolved = fs::canonicalize(&existing).ok()?;
    resolved.extend(rest.iter().rev());
    Some(resolved)
}

fn created(target: &Path, out: &Path) -> Result<Option<PathBuf>, Failed> {
    match fs::read_dir(target).map(|mut entries| entries.next().is_none()) {
        Ok(true) => Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let mut first = target.to_path_buf();
            while let Some(parent) = first.parent() {
                if parent.exists() {
                    break;
                }
                first = parent.to_path_buf();
            }
            Ok(Some(first))
        }
        _ => Err(Failed::new(
            "prune-folder-not-empty",
            &format!("{} isn't an empty folder", out.display()),
            "axle prune writes into a new or empty folder. Choose another, or delete this one first.",
        )),
    }
}

fn copied(root: &Path, file: &str, listed: &BTreeSet<&str>) -> bool {
    let source = root.join(file);
    match fs::symlink_metadata(&source) {
        Ok(metadata) if metadata.is_file() => true,
        Ok(metadata) if metadata.is_symlink() => fs::canonicalize(&source).is_ok_and(|found| {
            found.is_file()
                && found
                    .strip_prefix(root)
                    .is_ok_and(|inside| listed.contains(RelativePath::new(inside).as_str()))
        }),
        _ => false,
    }
}

fn shared(path: &str) -> bool {
    !path.contains('/') || install_folder(path)
}

fn install_folder(path: &str) -> bool {
    path.starts_with("patches/")
        || (path.starts_with(".yarn/")
            && !path.starts_with(".yarn/cache/")
            && !path.starts_with(".yarn/install-state"))
}

fn installs(path: &str) -> bool {
    INSTALL_FILES.contains(&path) || path.ends_with("/package.json") || install_folder(path)
}

fn lockfile(
    workspace: &Workspace,
    kept: &BTreeSet<usize>,
    production: Option<&BTreeMap<String, Manifest>>,
) -> Result<Option<(String, String)>, Failed> {
    let Some(file) = workspace
        .package_manager
        .lockfiles()
        .iter()
        .find(|file| workspace.root.join(file).is_file())
    else {
        return Ok(None);
    };
    let read = if *file == "bun.lockb" {
        Err(axle_lockfiles::Error::Binary)
    } else {
        let text = fs::read_to_string(workspace.root.join(file)).map_err(|error| {
            Failed::new(
                "could-not-read",
                &format!("couldn't read {file}: {error}"),
                "Check that the lockfile can be read, then run axle prune again.",
            )
        })?;
        let all = importers(workspace);
        let offset = usize::from(workspace.kind == Kind::Monorepo);
        let chosen: Vec<_> = all
            .into_iter()
            .enumerate()
            .filter(|(position, _)| *position < offset || kept.contains(&(position - offset)))
            .map(|(_, importer)| importer)
            .collect();
        if let Some(manifests) = production {
            let ranges: Vec<Vec<(String, String)>> = chosen
                .iter()
                .map(|importer| {
                    let installed = installed(manifests, importer.path);
                    importer
                        .ranges
                        .iter()
                        .filter(|(name, _)| installed(name))
                        .cloned()
                        .collect()
                })
                .collect();
            let chosen: Vec<Importer<'_>> = chosen
                .iter()
                .zip(&ranges)
                .map(|(importer, ranges)| Importer {
                    path: importer.path,
                    ranges,
                })
                .collect();
            axle_prune::production_lockfile(file, &text, &chosen)
        } else {
            axle_prune::trimmed(file, &text, &chosen)
        }
    };
    let text = read.map_err(|error| {
        let hint = if error == axle_lockfiles::Error::Binary {
            "Convert it to bun.lock with bun install --save-text-lockfile, then run axle prune again."
        } else {
            "Install with a version of your package manager that Axle reads, or update Axle, then run axle prune again."
        };
        Failed::new("prune-failed", &format!("couldn't trim {file}: {error}"), hint)
    })?;
    Ok(Some(((*file).to_owned(), text)))
}

struct Copy<'a> {
    root: &'a Path,
    files: &'a [String],
    replaced: &'a BTreeMap<String, String>,
    shown: &'a Path,
}

impl Copy<'_> {
    fn write(&self, target: &Path, part: &str, install_only: bool) -> Result<(), Failed> {
        let folder = target.join(part);
        for file in self.files {
            if (install_only && !installs(file)) || self.replaced.contains_key(file) {
                continue;
            }
            let destination = folder.join(file);
            destination
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::copy(self.root.join(file), &destination))
                .map_err(|error| self.not_written(part, file, &error))?;
        }
        for (file, text) in self.replaced {
            let destination = folder.join(file);
            destination
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::write(&destination, text))
                .map_err(|error| self.not_written(part, file, &error))?;
        }
        Ok(())
    }

    fn not_written(&self, part: &str, file: &str, error: &io::Error) -> Failed {
        let shown = self.shown.display().to_string().replace('\\', "/");
        let shown = [shown.trim_end_matches('/'), part, file]
            .into_iter()
            .filter(|piece| !piece.is_empty())
            .collect::<Vec<_>>()
            .join("/");
        Failed::new(
            "file-not-written",
            &format!("couldn't write {shown}: {error}"),
            "Check that you can write to the folder. Nothing was left behind.",
        )
    }
}
