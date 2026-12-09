use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::files::{self, inside, join, parent};
use crate::json::Json;

pub(crate) const MANIFEST: &str = "Cargo.toml";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Crate {
    pub name: String,
    pub folder: String,
    pub workspace: String,
    pub dependencies: Vec<String>,
    pub development: Vec<String>,
}

fn starts_workspace(text: &str) -> bool {
    text.lines().any(|line| line.trim() == "[workspace]")
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let path = fs::canonicalize(path).ok()?;
    let inner = path.strip_prefix(root).ok()?;
    Some(
        inner
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

fn metadata(root: &Path, manifest: &str) -> Result<Json, String> {
    let output = Command::new("cargo")
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--manifest-path",
        ])
        .arg(root.join(manifest))
        .current_dir(root)
        .output()
        .map_err(|error| format!("couldn't run cargo metadata: {error}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "cargo metadata failed for {manifest}: {}",
            reason.trim()
        ));
    }
    Json::parse(&String::from_utf8_lossy(&output.stdout)).map_err(|error| {
        format!("cargo metadata for {manifest} printed something that isn't JSON: {error}")
    })
}

struct Dependency {
    name: String,
    folder: Option<String>,
    development: bool,
}

fn read(root: &Path, metadata: &Json) -> (String, Vec<(Crate, Vec<Dependency>)>) {
    let workspace = metadata
        .get("workspace_root")
        .and_then(Json::as_str)
        .and_then(|folder| relative(root, Path::new(folder)))
        .unwrap_or_default();
    let members: Vec<&str> = metadata
        .get("workspace_members")
        .map(Json::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(Json::as_str)
        .collect();
    let crates = metadata
        .get("packages")
        .map(Json::as_array)
        .unwrap_or_default()
        .iter()
        .filter(|package| {
            package
                .get("id")
                .and_then(Json::as_str)
                .is_some_and(|id| members.contains(&id))
        })
        .filter_map(|package| {
            let manifest = PathBuf::from(package.get("manifest_path")?.as_str()?);
            let folder = relative(root, manifest.parent()?)?;
            let dependencies = package
                .get("dependencies")
                .map(Json::as_array)
                .unwrap_or_default()
                .iter()
                .filter(|dependency| matches!(dependency.get("source"), None | Some(Json::Null)))
                .filter_map(|dependency| {
                    Some(Dependency {
                        name: dependency.get("name")?.as_str()?.to_owned(),
                        folder: dependency
                            .get("path")
                            .and_then(Json::as_str)
                            .and_then(|path| relative(root, Path::new(path))),
                        development: dependency.get("kind").and_then(Json::as_str) == Some("dev"),
                    })
                })
                .collect();
            let found = Crate {
                name: package.get("name")?.as_str()?.to_owned(),
                folder,
                workspace: workspace.clone(),
                dependencies: Vec::new(),
                development: Vec::new(),
            };
            Some((found, dependencies))
        })
        .collect();
    (workspace, crates)
}

pub(crate) fn crates(root: &Path) -> Result<Vec<Crate>, String> {
    let canonical =
        fs::canonicalize(root).map_err(|error| format!("couldn't open the repository: {error}"))?;
    let manifests = files::listed(root, MANIFEST);
    let (workspaces, standalone): (Vec<&String>, Vec<&String>) =
        manifests.iter().partition(|manifest| {
            fs::read_to_string(root.join(manifest)).is_ok_and(|text| starts_workspace(&text))
        });
    let mut covered: Vec<String> = Vec::new();
    let mut found = Vec::new();
    for manifest in workspaces {
        let (workspace, crates) = read(&canonical, &metadata(root, manifest)?);
        covered.push(workspace);
        found.extend(crates);
    }
    for manifest in standalone {
        if !covered
            .iter()
            .any(|folder| inside(parent(manifest), folder))
        {
            found.extend(read(&canonical, &metadata(root, manifest)?).1);
        }
    }
    let folders: BTreeMap<String, String> = found
        .iter()
        .map(|(found, _)| (found.folder.clone(), found.name.clone()))
        .collect();
    Ok(found
        .into_iter()
        .map(|(mut found, dependencies)| {
            for dependency in dependencies {
                let name = dependency
                    .folder
                    .and_then(|folder| folders.get(&folder).cloned())
                    .unwrap_or(dependency.name);
                let kind = if dependency.development {
                    &mut found.development
                } else {
                    &mut found.dependencies
                };
                if !kind.contains(&name) {
                    kind.push(name);
                }
            }
            found
        })
        .collect())
}

pub(crate) fn lockfile(workspace: &str) -> String {
    join(workspace, "Cargo.lock")
}

#[cfg(test)]
mod tests {
    use super::{Crate, crates};
    use crate::testing::Repository;

    pub(super) fn manifest(name: &str, dependencies: &str) -> String {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{dependencies}"
        )
    }

    #[test]
    fn finds_workspace_members_and_standalone_crates() {
        let repository = Repository::new(&[
            (
                "rust/Cargo.toml",
                "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/draft\"]\n",
            ),
            (
                "rust/crates/api/Cargo.toml",
                &(manifest(
                    "api",
                    "core = { path = \"../core\" }\nlint = { path = \"../../../tools/lint\" }\n",
                ) + "\n[dev-dependencies]\ntesting = { path = \"../testing\" }\n"),
            ),
            ("rust/crates/core/Cargo.toml", &manifest("core", "")),
            (
                "rust/crates/testing/Cargo.toml",
                &manifest("testing", "core = { path = \"../core\" }\n"),
            ),
            ("rust/crates/draft/Cargo.toml", "[package\n"),
            ("tools/lint/Cargo.toml", &manifest("lint", "")),
            ("tools/lint/target/package/lint/Cargo.toml", "broken"),
        ]);
        for crate_folder in [
            "rust/crates/api",
            "rust/crates/core",
            "rust/crates/testing",
            "tools/lint",
        ] {
            repository.write(&[(&format!("{crate_folder}/src/lib.rs"), "")]);
        }
        let mut found = crates(repository.path()).expect("crates");
        found.sort_by(|a, b| a.folder.cmp(&b.folder));
        let crate_at = |name: &str,
                        folder: &str,
                        workspace: &str,
                        dependencies: &[&str],
                        development: &[&str]| Crate {
            name: name.to_owned(),
            folder: folder.to_owned(),
            workspace: workspace.to_owned(),
            dependencies: dependencies.iter().map(|name| (*name).to_owned()).collect(),
            development: development.iter().map(|name| (*name).to_owned()).collect(),
        };
        assert_eq!(
            found,
            [
                crate_at(
                    "api",
                    "rust/crates/api",
                    "rust",
                    &["core", "lint"],
                    &["testing"]
                ),
                crate_at("core", "rust/crates/core", "rust", &[], &[]),
                crate_at("testing", "rust/crates/testing", "rust", &["core"], &[]),
                crate_at("lint", "tools/lint", "tools/lint", &[], &[]),
            ]
        );
    }

    #[test]
    fn names_the_manifest_cargo_cannot_read() {
        let repository = Repository::new(&[("api/Cargo.toml", "[package\n")]);
        let error = crates(repository.path()).expect_err("a broken manifest");
        assert!(
            error.starts_with("cargo metadata failed for api/Cargo.toml: "),
            "{error}"
        );
    }
}
