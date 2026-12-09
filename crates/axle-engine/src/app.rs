use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use axle_repository::{PackageManager, Workspace};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstNode, CstRootNode};

use crate::create;
use crate::edits::{self, Change};
use crate::failed::Failed;
use crate::generate;
use crate::tooling::{self, Linkable, Shared};

const APPS: &str = "apps";
const PACKAGES: &str = "packages";
const PACKAGE_JSON: &str = "package.json";
const GITIGNORE: &str = ".gitignore";
const SKIPPED: [&str; 16] = [
    "node_modules",
    ".git",
    "dist",
    "build",
    "coverage",
    ".next",
    ".nuxt",
    ".output",
    ".svelte-kit",
    ".angular",
    ".expo",
    ".astro",
    ".react-router",
    ".turbo",
    ".axle",
    "out",
];
const NESTED: [&str; 9] = [
    ".git",
    "package-lock.json",
    "pnpm-lock.yaml",
    "pnpm-workspace.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    ".yarnrc.yml",
    ".npmrc",
];
const TSCONFIGS: [&str; 3] = ["tsconfig.json", "tsconfig.app.json", "tsconfig.node.json"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    App,
    Package,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Starter {
    Tool {
        package: &'static str,
        arguments: &'static [&'static str],
    },
    Template(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Framework {
    pub name: &'static str,
    pub title: &'static str,
    pub kind: Kind,
    pub starter: Starter,
}

pub const FRAMEWORKS: [Framework; 12] = [
    Framework {
        name: "next",
        title: "Next.js, from create-next-app",
        kind: Kind::App,
        starter: Starter::Tool {
            package: "create-next-app",
            arguments: &["{folder}", "--yes", "--skip-install", "--disable-git"],
        },
    },
    Framework {
        name: "react",
        title: "React on Vite, from create-vite",
        kind: Kind::App,
        starter: Starter::Tool {
            package: "create-vite",
            arguments: &["{folder}", "--template", "react-ts", "--no-interactive"],
        },
    },
    Framework {
        name: "react-router",
        title: "React Router, from create-react-router",
        kind: Kind::App,
        starter: Starter::Tool {
            package: "create-react-router",
            arguments: &["{folder}", "--yes", "--no-install", "--no-git-init"],
        },
    },
    Framework {
        name: "vue",
        title: "Vue with Vue Router, Pinia and Vitest, from create-vue",
        kind: Kind::App,
        starter: Starter::Tool {
            package: "create-vue",
            arguments: &["{folder}", "--ts", "--router", "--pinia", "--vitest"],
        },
    },
    Framework {
        name: "nuxt",
        title: "Nuxt, from create-nuxt",
        kind: Kind::App,
        starter: Starter::Tool {
            package: "create-nuxt",
            arguments: &[
                "{folder}",
                "--template",
                "minimal",
                "--no-install",
                "--gitInit",
                "false",
                "--packageManager",
                "{manager}",
                "--no-modules",
            ],
        },
    },
    Framework {
        name: "sveltekit",
        title: "SvelteKit, from sv create",
        kind: Kind::App,
        starter: Starter::Tool {
            package: "sv",
            arguments: &[
                "create",
                "{folder}",
                "--template",
                "minimal",
                "--types",
                "ts",
                "--no-add-ons",
                "--no-install",
            ],
        },
    },
    Framework {
        name: "astro",
        title: "Astro, from create-astro",
        kind: Kind::App,
        starter: Starter::Tool {
            package: "create-astro",
            arguments: &[
                "{folder}",
                "--template",
                "minimal",
                "--no-install",
                "--no-git",
                "--yes",
            ],
        },
    },
    Framework {
        name: "angular",
        title: "Angular, from the Angular CLI",
        kind: Kind::App,
        starter: Starter::Tool {
            package: "@angular/cli",
            arguments: &[
                "new",
                "{name}",
                "--directory",
                "{folder}",
                "--defaults",
                "--skip-install",
                "--skip-git",
            ],
        },
    },
    Framework {
        name: "express",
        title: "An Express API, from the Axle templates",
        kind: Kind::App,
        starter: Starter::Template("express/apps/api"),
    },
    Framework {
        name: "nestjs",
        title: "NestJS, from the Nest CLI",
        kind: Kind::App,
        starter: Starter::Tool {
            package: "@nestjs/cli",
            arguments: &[
                "new",
                "{name}",
                "--directory",
                "{folder}",
                "--skip-install",
                "--skip-git",
                "--package-manager",
                "{manager}",
            ],
        },
    },
    Framework {
        name: "expo",
        title: "React Native with Expo, from create-expo-app",
        kind: Kind::App,
        starter: Starter::Tool {
            package: "create-expo-app",
            arguments: &["{folder}", "--no-install", "--yes"],
        },
    },
    Framework {
        name: "library",
        title: "A library built with tsdown and tested with Vitest, from the Axle templates",
        kind: Kind::Package,
        starter: Starter::Template("library/packages/lib"),
    },
];

pub fn offered(kind: Kind) -> impl Iterator<Item = Framework> {
    FRAMEWORKS
        .into_iter()
        .filter(move |framework| framework.kind == kind)
}

pub fn framework(name: &str, kind: Kind) -> Result<Framework, Failed> {
    let generator = match kind {
        Kind::App => generate::APP,
        Kind::Package => generate::PACKAGE,
    };
    offered(kind)
        .find(|framework| framework.name == name)
        .ok_or_else(|| {
            let names: Vec<&str> = offered(kind).map(|framework| framework.name).collect();
            Failed::new(
                "unknown-framework",
                &format!("axle generate {generator} doesn't know a framework named {name}"),
                format!(
                    "Choose one of {}, or copy one with --copy.",
                    names.join(", ")
                ),
            )
        })
}

pub fn folder(
    workspace: &Workspace,
    name: &str,
    given: Option<&str>,
    kind: Kind,
) -> Result<String, Failed> {
    match kind {
        Kind::App => generate::new_folder(workspace, name, given, APPS, generate::APP),
        Kind::Package => generate::new_folder(workspace, name, given, PACKAGES, generate::PACKAGE),
    }
}

fn runner(manager: PackageManager, root: &Path) -> Vec<&'static str> {
    match manager {
        PackageManager::Pnpm => vec!["pnpm", "dlx"],
        PackageManager::Bun => vec!["bunx"],
        PackageManager::Yarn if root.join(".yarnrc.yml").is_file() => vec!["yarn", "dlx"],
        _ => vec!["npx", "--yes"],
    }
}

#[must_use]
pub fn parent(folder: &str) -> &str {
    folder.rsplit_once('/').map_or("", |(parent, _)| parent)
}

#[must_use]
pub fn command(
    workspace: &Workspace,
    package: &str,
    arguments: &[&str],
    name: &str,
    folder: &str,
) -> Vec<String> {
    let base = name.rsplit('/').next().unwrap_or(name);
    let folder = folder.rsplit('/').next().unwrap_or(folder);
    let mut command: Vec<String> = runner(workspace.package_manager, &workspace.root)
        .into_iter()
        .map(str::to_owned)
        .collect();
    command.push(format!("{package}@latest"));
    command.extend(arguments.iter().map(|argument| {
        argument
            .replace("{folder}", folder)
            .replace("{name}", base)
            .replace("{manager}", workspace.package_manager.program())
    }));
    command
}

fn taken(workspace: &Workspace, folder: &str) -> Result<(), Failed> {
    let target = workspace.root.join(folder);
    if fs::read_dir(&target).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err(Failed::new(
            "generated-file-exists",
            &format!("{folder} is already there"),
            "axle generate never overwrites a file. Give the app another name or --folder. Nothing was written.",
        ));
    }
    Ok(())
}

pub fn scaffold(workspace: &Workspace, command: &[String], folder: &str) -> Result<(), Failed> {
    taken(workspace, folder)?;
    let failed = |reason: String| {
        Failed::new(
            "app-not-created",
            &format!("{} didn't finish: {reason}", command.join(" ")),
            "Fix what it printed, then run axle generate again.",
        )
    };
    let (program, arguments) = command
        .split_first()
        .ok_or_else(|| failed("there's no command".to_owned()))?;
    let program =
        which::which(program).map_err(|_| failed(format!("{program} isn't installed")))?;
    let location = workspace.root.join(parent(folder));
    fs::create_dir_all(&location).map_err(|error| not_written(&location, &error))?;
    let status = Command::new(program)
        .args(arguments)
        .current_dir(&location)
        .stdin(Stdio::inherit())
        .status()
        .map_err(|error| failed(error.to_string()))?;
    if !status.success() {
        return Err(failed(status.code().map_or_else(
            || "it was stopped".to_owned(),
            |code| format!("it stopped with exit code {code}"),
        )));
    }
    if !workspace.root.join(folder).join(PACKAGE_JSON).is_file() {
        return Err(failed(format!("it wrote no {folder}/{PACKAGE_JSON}")));
    }
    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> Result<(), Failed> {
    edits::copy_folder(from, to, &SKIPPED, "axle generate")
}

fn unreadable(path: &Path, error: &std::io::Error) -> Failed {
    edits::unreadable(&path.display().to_string(), error, "axle generate")
}

fn not_written(path: &Path, error: &std::io::Error) -> Failed {
    Failed::new(
        "file-not-written",
        &format!("couldn't write {}: {error}", path.display()),
        "Check that the folder can be written to, then run axle generate again.",
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Copied {
    Package(PathBuf),
    GitHub {
        repository: String,
        reference: Option<String>,
        path: String,
    },
}

pub fn copied(workspace: &Workspace, source: &str) -> Result<Copied, Failed> {
    if let Some(rest) = source
        .strip_prefix("https://github.com/")
        .or_else(|| source.strip_prefix("github.com/"))
    {
        let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
        return match parts.as_slice() {
            [owner, repository] => Ok(Copied::GitHub {
                repository: format!("{owner}/{}", repository.trim_end_matches(".git")),
                reference: None,
                path: String::new(),
            }),
            [owner, repository, "tree", reference, path @ ..] => Ok(Copied::GitHub {
                repository: format!("{owner}/{repository}"),
                reference: Some((*reference).to_owned()),
                path: path.join("/"),
            }),
            _ => Err(Failed::new(
                "copy-source-unknown",
                &format!("{source} isn't a GitHub repository or folder address"),
                "Give one such as https://github.com/owner/repository/tree/main/apps/web.",
            )),
        };
    }
    if let Some(package) = workspace
        .packages
        .iter()
        .find(|package| package.name == source)
    {
        return Ok(Copied::Package(workspace.root.join(package.path.as_str())));
    }
    let folder = workspace.root.join(source);
    if folder.join(PACKAGE_JSON).is_file() {
        return Ok(Copied::Package(folder));
    }
    Err(Failed::new(
        "copy-source-unknown",
        &format!(
            "there's no package named {source} in the workspace, and no folder with a package.json there"
        ),
        "Give a package's name, its folder, or a GitHub address.",
    ))
}

pub fn from_template(workspace: &Workspace, path: &str, folder: &str) -> Result<(), Failed> {
    taken(workspace, folder)?;
    let target = workspace.root.join(folder);
    create::download_template(path, &target, &SKIPPED)?;
    if target.join(PACKAGE_JSON).is_file() {
        tooling::without_linter(&target, Shared::of(workspace).linter())
    } else {
        Err(Failed::new(
            "templates-unreachable",
            &format!("the Axle templates have no {path}/{PACKAGE_JSON}"),
            "Update Axle, whose templates may have moved, then run axle generate again.",
        ))
    }
}

pub fn copy(workspace: &Workspace, source: &Copied, folder: &str) -> Result<(), Failed> {
    taken(workspace, folder)?;
    let target = workspace.root.join(folder);
    match source {
        Copied::Package(from) => copy_folder(from, &target),
        Copied::GitHub {
            repository,
            reference,
            path,
        } => {
            create::download_folder(repository, reference.as_deref(), path, &target, &SKIPPED)?;
            if target.join(PACKAGE_JSON).is_file() {
                Ok(())
            } else {
                Err(Failed::new(
                    "copy-source-unknown",
                    &format!("github.com/{repository}/{path} has no {PACKAGE_JSON}"),
                    "Give the address of a folder that holds a package.",
                ))
            }
        }
    }
}

fn edit(file: &Path, change: impl FnOnce(&CstRootNode)) -> Result<(), Failed> {
    let text = fs::read_to_string(file).map_err(|error| unreadable(file, &error))?;
    let root = CstRootNode::parse(&text, &ParseOptions::default()).map_err(|error| {
        Failed::new(
            "file-has-a-mistake",
            &format!("{} has a mistake: {}", file.display(), error.kind()),
            "Fix it, then run axle generate again.",
        )
    })?;
    change(&root);
    let after = root.to_string();
    if after != text {
        fs::write(file, after).map_err(|error| not_written(file, &error))?;
    }
    Ok(())
}

fn extended(folder: &Path, base: &str) -> Result<(), Failed> {
    for file in TSCONFIGS {
        let path = folder.join(file);
        if !path.is_file() {
            continue;
        }
        edit(&path, |root| {
            let Some(object) = root.object_value() else {
                return;
            };
            if object.get("compilerOptions").is_none() {
                return;
            }
            match object.get("extends").and_then(|property| property.value()) {
                None => {
                    object.insert(0, "extends", CstInputValue::String(base.to_owned()));
                }
                Some(CstNode::Leaf(_)) => {
                    let Some(property) = object.get("extends") else {
                        return;
                    };
                    let current = property
                        .value()
                        .and_then(|value| value.as_string_lit())
                        .and_then(|value| value.decoded_value().ok())
                        .unwrap_or_default();
                    if current != base {
                        property.set_value(CstInputValue::Array(vec![
                            CstInputValue::String(base.to_owned()),
                            CstInputValue::String(current),
                        ]));
                    }
                }
                Some(value) => {
                    if let Some(list) = value.as_array()
                        && !list.elements().iter().any(|element| {
                            element
                                .as_string_lit()
                                .and_then(|value| value.decoded_value().ok())
                                .as_deref()
                                == Some(base)
                        })
                    {
                        list.insert(0, CstInputValue::String(base.to_owned()));
                    }
                }
            }
        })?;
    }
    Ok(())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Linking {
    pub kept: Vec<String>,
}

pub fn link(workspace: &Workspace, name: &str, folder: &str) -> Result<Linking, Failed> {
    linked_at(&Linkable::of(workspace), name, folder)
}

pub fn rehearsed_link(
    workspace: &Workspace,
    name: &str,
    folder: &str,
    changes: Vec<Change>,
) -> Result<(Vec<Change>, Linking), Failed> {
    let linkable = Linkable::of(workspace);
    if linkable.shared.is_empty() {
        return Ok((changes, Linking::default()));
    }
    let scratch =
        tempfile::tempdir().map_err(|error| not_written(&std::env::temp_dir(), &error))?;
    let stage = scratch.path();
    let ignore = workspace.root.join(GITIGNORE);
    if ignore.is_file() {
        fs::copy(&ignore, stage.join(GITIGNORE)).map_err(|error| not_written(stage, &error))?;
    }
    for shared in linkable.shared.folders() {
        if let Ok(inside) = shared.strip_prefix(&workspace.root) {
            copy_folder(shared, &stage.join(inside))?;
        }
    }
    for change in &changes {
        let path = stage.join(&change.file);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| not_written(parent, &error))?;
        }
        fs::write(&path, &change.after).map_err(|error| not_written(&path, &error))?;
    }
    let staged = Linkable {
        root: stage,
        manager: linkable.manager,
        ranges: linkable.ranges.clone(),
        shared: linkable.shared.moved(&workspace.root, stage),
    };
    let linking = linked_at(&staged, name, folder)?;
    let mut files: Vec<String> = changes.iter().map(|change| change.file.clone()).collect();
    for file in edits::files_under(stage) {
        if !files.contains(&file) {
            files.push(file);
        }
    }
    let rehearsed = files
        .into_iter()
        .filter_map(|file| {
            let after = fs::read_to_string(stage.join(&file)).ok()?;
            let before = fs::read_to_string(workspace.root.join(&file)).ok();
            (before.as_deref() != Some(after.as_str())).then_some(Change {
                file,
                before,
                after,
            })
        })
        .collect();
    Ok((rehearsed, linking))
}

fn linked_at(linkable: &Linkable<'_>, name: &str, folder: &str) -> Result<Linking, Failed> {
    let target = linkable.root.join(folder);
    for nested in NESTED {
        let path = target.join(nested);
        let removed = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else if path.is_file() {
            fs::remove_file(&path)
        } else {
            continue;
        };
        removed.map_err(|error| not_written(&path, &error))?;
    }
    edit(&target.join(PACKAGE_JSON), |root| {
        if let Some(object) = root.object_value() {
            match object.get("name") {
                Some(property) => property.set_value(CstInputValue::String(name.to_owned())),
                None => {
                    object.insert(0, "name", CstInputValue::String(name.to_owned()));
                }
            }
        }
    })?;
    if let Some(base) = linkable.shared.typescript() {
        extended(&target, &format!("{base}/base.json"))?;
    }
    let typescript = target.join("tsconfig.json").is_file();
    let kept = tooling::link_project(linkable, &target, typescript)?;
    Ok(Linking {
        kept: kept
            .into_iter()
            .map(|file| format!("{folder}/{file}"))
            .collect(),
    })
}
