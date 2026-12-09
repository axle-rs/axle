use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use axle_boundaries::{Dependency, Import, Problem, Side, Via};
use axle_config::{Config, Source};
use axle_repository::{Folders, Package, PackageKind, PackageManager, Workspace};
use serde_json::Value;

use crate::edits::CONFIG;
use crate::failed::Failed;
use crate::imports::resolved;
use crate::release::MANIFEST;

const DECLARING: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub problems: Vec<Problem>,
    pub projects: usize,
    pub dependencies: usize,
    pub imports: usize,
}

struct Imported<'a> {
    file: &'a str,
    specifier: &'a str,
}

struct Scan<'a> {
    workspace: &'a Workspace,
    folders: Folders<'a>,
    positions: HashMap<&'a str, usize>,
    chosen: &'a [bool],
    reported: BTreeSet<(usize, String)>,
    through: BTreeMap<(usize, usize), Imported<'a>>,
    manifests: BTreeMap<usize, BTreeSet<String>>,
    texts: HashMap<String, Option<String>>,
    shared: BTreeSet<String>,
}

pub fn check(workspace: &Workspace, config: &Config, chosen: &[bool]) -> Result<Checked, Failed> {
    let imports = axle_imports::imports(&workspace.root);
    let mut scan = Scan {
        workspace,
        folders: workspace.folders(),
        positions: workspace.positions(),
        chosen,
        reported: BTreeSet::new(),
        through: BTreeMap::new(),
        manifests: BTreeMap::new(),
        texts: HashMap::new(),
        shared: declared(&workspace.root, ""),
    };
    let mut checked = Checked {
        projects: chosen.iter().filter(|chosen| **chosen).count(),
        ..Checked::default()
    };
    for (file, specifiers) in &imports {
        scan.file(config, file, specifiers, &mut checked);
    }
    let edges = scan.edges();
    checked.dependencies = edges.len();
    if !config.boundaries.rules.is_empty() {
        for (from, to) in edges {
            let problems = scan.ruled(config, from, to);
            checked.problems.extend(problems);
        }
    }
    checked
        .problems
        .extend(crate::plugins::violations(workspace, config, chosen)?);
    checked.problems.sort_by(|one, other| {
        (&one.file, one.line, &one.message).cmp(&(&other.file, other.line, &other.message))
    });
    Ok(checked)
}

impl<'a> Scan<'a> {
    fn file(
        &mut self,
        config: &Config,
        file: &'a str,
        specifiers: &'a [String],
        checked: &mut Checked,
    ) {
        let workspace = self.workspace;
        let settings = &config.boundaries;
        let Some(owner) = self.folders.owner(file).filter(|owner| self.chosen[*owner]) else {
            return;
        };
        let package = &workspace.packages[owner];
        let specifiers: BTreeSet<&'a String> = specifiers.iter().collect();
        for specifier in specifiers {
            if axle_boundaries::ignored(&settings.ignore_imports, specifier) {
                continue;
            }
            checked.imports += 1;
            let target = match axle_boundaries::import(specifier) {
                Import::Relative(relative) => {
                    let Some(target) = resolved(file, relative)
                        .and_then(|path| self.folders.owner(&format!("{path}/")))
                        .filter(|target| *target != owner)
                    else {
                        continue;
                    };
                    if settings.undeclared_imports {
                        let other = &workspace.packages[target];
                        checked.problems.push(axle_boundaries::crossing(
                            &package.name,
                            file,
                            self.importing(file, specifier),
                            specifier,
                            &other.name,
                            package.kind == PackageKind::Package
                                && other.kind == PackageKind::Package,
                        ));
                    }
                    target
                }
                Import::Package(name) => {
                    if name == package.name {
                        continue;
                    }
                    if settings.undeclared_imports
                        && package.kind == PackageKind::Package
                        && !self.declares(owner, name)
                        && self.reported.insert((owner, name.to_owned()))
                    {
                        checked.problems.push(axle_boundaries::undeclared(
                            &package.name,
                            file,
                            self.importing(file, specifier),
                            name,
                            &manifest(package.path.as_str()),
                            &installing(workspace, package, name),
                        ));
                    }
                    let Some(&target) = self.positions.get(name) else {
                        continue;
                    };
                    target
                }
                Import::Other => continue,
            };
            self.through
                .entry((owner, target))
                .or_insert(Imported { file, specifier });
        }
    }

    fn own(&mut self, owner: usize) -> &BTreeSet<String> {
        let workspace = self.workspace;
        self.manifests
            .entry(owner)
            .or_insert_with(|| declared(&workspace.root, workspace.packages[owner].path.as_str()))
    }

    fn declares(&mut self, owner: usize, name: &str) -> bool {
        axle_boundaries::declares(self.own(owner), name)
            || axle_boundaries::declares(&self.shared, name)
    }

    fn text(&mut self, file: &str) -> Option<&str> {
        let root = &self.workspace.root;
        self.texts
            .entry(file.to_owned())
            .or_insert_with(|| fs::read_to_string(root.join(file)).ok())
            .as_deref()
    }

    fn importing(&mut self, file: &str, specifier: &str) -> Option<usize> {
        importing(self.text(file)?, specifier)
    }

    fn edges(&self) -> BTreeSet<(usize, usize)> {
        let mut edges: BTreeSet<(usize, usize)> = self.through.keys().copied().collect();
        for (from, package) in self.workspace.packages.iter().enumerate() {
            if self.chosen[from] {
                edges.extend(
                    package
                        .dependencies
                        .iter()
                        .filter_map(|name| self.positions.get(name.as_str()))
                        .map(|to| (from, *to)),
                );
            }
        }
        edges
    }

    fn ruled(&mut self, config: &Config, from: usize, to: usize) -> Vec<Problem> {
        let workspace = self.workspace;
        let package = &workspace.packages[from];
        let target = &workspace.packages[to];
        let folder = package.path.as_str();
        let implicit = config
            .implicit_dependencies(folder)
            .filter(|found| found.value.contains(&target.name));
        let (via, file, line, searched): (Via, String, Option<usize>, Option<&str>) =
            if package.dependencies.contains(&target.name) && self.own(from).contains(&target.name)
            {
                (
                    Via::Manifest,
                    manifest(folder),
                    None,
                    Some(target.name.as_str()),
                )
            } else if let Some(found) = implicit {
                match found.from {
                    Source::File { path, line } => (Via::Implicit, path, Some(line), None),
                    _ => (Via::Implicit, CONFIG.to_owned(), None, None),
                }
            } else if let Some(imported) = self.through.get(&(from, to)) {
                (
                    Via::Import,
                    imported.file.to_owned(),
                    None,
                    Some(imported.specifier),
                )
            } else {
                (Via::Plugin, CONFIG.to_owned(), None, None)
            };
        let mut dependency = Dependency {
            from: Side {
                name: &package.name,
                tags: &package.tags,
            },
            to: Side {
                name: &target.name,
                tags: &target.tags,
            },
            via: via.clone(),
            file,
            line,
        };
        let problems = axle_boundaries::broken(&config.boundaries.rules, &dependency);
        match searched {
            Some(searched) if !problems.is_empty() => {
                let text = self.text(&dependency.file);
                dependency.line = text.and_then(|text| {
                    if via == Via::Manifest {
                        listing(text, searched)
                    } else {
                        importing(text, searched)
                    }
                });
                axle_boundaries::broken(&config.boundaries.rules, &dependency)
            }
            _ => problems,
        }
    }
}

fn manifest(folder: &str) -> String {
    if folder.is_empty() || folder == "." {
        MANIFEST.to_owned()
    } else {
        format!("{folder}/{MANIFEST}")
    }
}

fn installing(workspace: &Workspace, package: &Package, name: &str) -> String {
    let folder = package.path.as_str();
    if folder.is_empty() || folder == "." {
        return format!("{} add {name}", workspace.package_manager.program());
    }
    match workspace.package_manager {
        PackageManager::Pnpm | PackageManager::Nub | PackageManager::Aube => format!(
            "{} add {name} --filter {}",
            workspace.package_manager.program(),
            package.name
        ),
        PackageManager::Npm => format!("npm install {name} --workspace {folder}"),
        PackageManager::Yarn => format!("yarn workspace {} add {name}", package.name),
        PackageManager::Bun => format!("bun add {name} --cwd {folder}"),
    }
}

fn declared(root: &Path, folder: &str) -> BTreeSet<String> {
    let text = fs::read_to_string(root.join(manifest(folder))).unwrap_or_default();
    let Ok(Value::Object(fields)) = serde_json::from_str::<Value>(&text) else {
        return BTreeSet::new();
    };
    DECLARING
        .iter()
        .filter_map(|field| fields.get(*field).and_then(Value::as_object))
        .flat_map(|names| names.keys().cloned())
        .collect()
}

fn importing(text: &str, specifier: &str) -> Option<usize> {
    let wanted = ['"', '\'', '`'].map(|quote| format!("{quote}{specifier}{quote}"));
    text.lines()
        .position(|line| {
            let code = line.trim_start();
            !code.starts_with("//")
                && !code.starts_with('*')
                && !code.starts_with("/*")
                && ["import", "from", "require", "export"]
                    .iter()
                    .any(|keyword| code.contains(keyword))
                && wanted.iter().any(|wanted| code.contains(wanted.as_str()))
        })
        .map(|index| index + 1)
}

fn listing(text: &str, name: &str) -> Option<usize> {
    let mut line = 1;
    let mut depth = 0usize;
    let mut section = false;
    let mut key: Option<String> = None;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\n' => line += 1,
            '{' => {
                depth += 1;
                if depth == 2 {
                    section = key.as_deref().is_some_and(|key| DECLARING.contains(&key));
                }
                key = None;
            }
            '}' => {
                if depth == 2 {
                    section = false;
                }
                depth = depth.saturating_sub(1);
            }
            '"' => {
                let start = line;
                let mut string = String::new();
                while let Some(next) = characters.next() {
                    match next {
                        '\\' => string.extend(characters.next()),
                        '"' => break,
                        other => {
                            if other == '\n' {
                                line += 1;
                            }
                            string.push(other);
                        }
                    }
                }
                while let Some(space) = characters.next_if(|next| next.is_whitespace()) {
                    if space == '\n' {
                        line += 1;
                    }
                }
                if characters.peek() == Some(&':') {
                    if section && depth == 2 && string == name {
                        return Some(start);
                    }
                    key = Some(string);
                }
            }
            _ => {}
        }
    }
    None
}
