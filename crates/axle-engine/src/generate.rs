use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use axle_config::Config;
use axle_generate::{
    Contents, Creates, DEFINITION, Error, Generator, Project, Repository, Variable,
};
use axle_globwalk::Matcher;
use axle_plugin::Manifest;
use axle_repository::Workspace;
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstObject, CstRootNode};
use serde_json::{Value, json};

use crate::app;
use crate::catalog;
use crate::ci::{self, CI};
use crate::edits::{APPS, Change, GITIGNORE, MANIFEST, PACKAGES};
use crate::failed::Failed;
use crate::plugins;
use crate::relocate::{self, MOVE, REMOVE};
use crate::tooling::{self, Linked, Shared, json_file, pretty};

pub const PACKAGE: &str = "package";
pub const APP: &str = "app";
const BUILT_IN: [&str; 5] = [PACKAGE, APP, CI, MOVE, REMOVE];
const PACKAGE_DESCRIPTION: &str = "A new package in the workspace, ready to build";
const APP_DESCRIPTION: &str = "A new app, from a framework's own tool, a copy, or empty";
const PACKAGE_NAME: &str = "(@[a-z0-9~-][a-z0-9._~-]*/)?[a-z0-9~-][a-z0-9._~-]*";
const TYPESCRIPT: &str = "typescript";
const TSCONFIG_BASE: &str = "base.json";
const PLUGIN: char = ':';
pub const NAME: &str = "name";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    BuiltIn,
    Repository,
    Plugin(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub description: String,
    pub origin: Origin,
}

#[derive(Debug)]
pub enum Chosen {
    Package,
    App,
    Ci,
    Move,
    Remove,
    Custom(Box<Generator>),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Planned {
    pub changes: Vec<Change>,
    pub next: Vec<String>,
    pub created: Option<String>,
    pub kept: Vec<String>,
}

impl Chosen {
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Package => PACKAGE,
            Self::App => APP,
            Self::Ci => CI,
            Self::Move => MOVE,
            Self::Remove => REMOVE,
            Self::Custom(generator) => &generator.name,
        }
    }

    #[must_use]
    pub fn variables(&self, workspace: &Workspace) -> Vec<Variable> {
        match self {
            Self::Package => vec![
                Variable::new(NAME, "The package's name", PACKAGE_NAME)
                    .helped("Its name in package.json, such as @acme/utils."),
            ],
            Self::App => vec![
                Variable::new(NAME, "The app's name", PACKAGE_NAME)
                    .helped("Its name in package.json, such as web."),
            ],
            Self::Ci => ci::variables(workspace),
            Self::Move => vec![
                Variable::package(NAME, "The package to move")
                    .helped("Its dependents, imports and TypeScript paths follow it."),
            ],
            Self::Remove => vec![
                Variable::package(NAME, "The package to remove")
                    .helped("Axle refuses while another package depends on it."),
            ],
            Self::Custom(generator) => generator.variables.clone(),
        }
    }
}

pub fn list(workspace: &Workspace, config: &Config) -> Result<Vec<Listed>, Failed> {
    let mut listed = vec![
        Listed {
            name: PACKAGE.to_owned(),
            description: PACKAGE_DESCRIPTION.to_owned(),
            origin: Origin::BuiltIn,
        },
        Listed {
            name: APP.to_owned(),
            description: APP_DESCRIPTION.to_owned(),
            origin: Origin::BuiltIn,
        },
        Listed {
            name: CI.to_owned(),
            description: ci::DESCRIPTION.to_owned(),
            origin: Origin::BuiltIn,
        },
        Listed {
            name: MOVE.to_owned(),
            description: relocate::MOVE_DESCRIPTION.to_owned(),
            origin: Origin::BuiltIn,
        },
        Listed {
            name: REMOVE.to_owned(),
            description: relocate::REMOVE_DESCRIPTION.to_owned(),
            origin: Origin::BuiltIn,
        },
    ];
    for (name, folder) in repository_generators(config)? {
        let generator = Generator::read(&name, &folder)?;
        listed.push(Listed {
            name,
            description: generator.description,
            origin: Origin::Repository,
        });
    }
    for entry in &config.plugins {
        for (name, folder) in plugin_generators(workspace, config, &entry.name)? {
            let generator = Generator::read(&name, &folder)?;
            listed.push(Listed {
                name,
                description: generator.description,
                origin: Origin::Plugin(entry.name.clone()),
            });
        }
    }
    Ok(listed)
}

#[must_use]
pub fn addable_plugins(config: &Config) -> Vec<catalog::Listed> {
    catalog::plugins()
        .into_iter()
        .filter(|listed| {
            !listed.generators.is_empty()
                && !config.plugins.iter().any(|entry| entry.name == listed.name)
        })
        .collect()
}

#[must_use]
pub fn plugin_title(workspace: &Workspace, config: &Config, plugin: &str) -> Option<String> {
    let entry = config.plugins.iter().find(|entry| entry.name == plugin)?;
    let located = plugins::plugin(&workspace.root, entry).ok()?;
    Manifest::read(&entry.name, &located.folder)
        .ok()
        .and_then(|(manifest, _)| manifest.title)
}

pub fn creators(
    workspace: &Workspace,
    config: &Config,
    creates: Creates,
) -> Result<Vec<Generator>, Failed> {
    let mut found = Vec::new();
    for entry in &config.plugins {
        for (name, folder) in plugin_generators(workspace, config, &entry.name)? {
            let generator = Generator::read(&name, &folder)?;
            if generator.creates == Some(creates) {
                found.push(generator);
            }
        }
    }
    Ok(found)
}

#[must_use]
pub fn missing_plugin(config: &Config, name: &str) -> Option<String> {
    let (plugin, _) = name.split_once(PLUGIN)?;
    if config.plugins.iter().any(|entry| entry.name == plugin) {
        return None;
    }
    catalog::plugins()
        .into_iter()
        .any(|listed| listed.name == plugin)
        .then(|| plugin.to_owned())
}

#[must_use]
pub fn plugin_not_added(plugin: &str) -> Failed {
    Failed::new(
        "plugin-not-added",
        &format!("the plugin {plugin} isn't added to axle.toml, so its generators can't run"),
        format!("Run axle add {plugin} first, or run axle generate again with --add to add it."),
    )
}

pub fn find(workspace: &Workspace, config: &Config, name: &str) -> Result<Chosen, Failed> {
    if let Some(plugin) = missing_plugin(config, name) {
        return Err(plugin_not_added(&plugin));
    }
    match name {
        PACKAGE => return Ok(Chosen::Package),
        APP => return Ok(Chosen::App),
        CI => return Ok(Chosen::Ci),
        MOVE => return Ok(Chosen::Move),
        REMOVE => return Ok(Chosen::Remove),
        _ => {}
    }
    let found = match name.split_once(PLUGIN) {
        Some((plugin, _)) if config.plugins.iter().any(|entry| entry.name == plugin) => {
            plugin_generators(workspace, config, plugin)?
        }
        Some(_) => Vec::new(),
        None => repository_generators(config)?,
    };
    match found.into_iter().find(|(found, _)| found == name) {
        Some((name, folder)) => Ok(Chosen::Custom(Box::new(Generator::read(&name, &folder)?))),
        None => Err(Failed::new(
            "unknown-generator",
            &format!("there's no generator named {name}"),
            "Run axle generate to list the generators.",
        )),
    }
}

fn configuration(name: &str) -> bool {
    name.rsplit('/').next().unwrap_or(name).ends_with("config")
}

#[must_use]
pub fn packages(workspace: &Workspace, variable: &Variable) -> Vec<String> {
    let projects: Vec<&axle_repository::Package> = workspace
        .packages
        .iter()
        .filter(|package| !configuration(&package.name))
        .collect();
    let using: Vec<&axle_repository::Package> = projects
        .iter()
        .copied()
        .filter(|package| {
            variable.uses.iter().any(|used| {
                package.ranges.iter().any(|(name, _)| name == used)
                    || package.dependencies.contains(used)
            })
        })
        .collect();
    let chosen = if using.is_empty() { projects } else { using };
    chosen.iter().map(|package| package.name.clone()).collect()
}

pub fn plan(
    workspace: &Workspace,
    config: &Config,
    chosen: &Chosen,
    values: &BTreeMap<String, String>,
    folder: Option<&str>,
) -> Result<Planned, Failed> {
    let mut created = None;
    let (files, next): (Vec<(String, Contents)>, Vec<String>) = match chosen {
        Chosen::Package | Chosen::App => (
            texts(package(
                workspace,
                values,
                folder,
                if matches!(chosen, Chosen::App) {
                    APPS
                } else {
                    PACKAGES
                },
                chosen.name(),
            )?),
            vec![format!(
                "Run {} install to link the new package into the workspace.",
                workspace.package_manager.program()
            )],
        ),
        Chosen::Ci => {
            let (files, next) = ci::files(workspace, config, values);
            (texts(relocated(chosen, files, folder)?), next)
        }
        Chosen::Move | Chosen::Remove => {
            let relocation = relocation(workspace, chosen, values, folder)?;
            return Ok(Planned {
                changes: relocation.changes,
                next: relocation.next,
                created: None,
                kept: Vec::new(),
            });
        }
        Chosen::Custom(generator) => {
            let (files, next, place) = custom(workspace, generator, values, folder)?;
            created = place;
            (files, next)
        }
    };
    let changes = changes(workspace, chosen, files)?;
    let (changes, kept) = match &created {
        Some(place) => {
            let name = values.get(NAME).map_or("", String::as_str);
            let (changes, linking) = app::rehearsed_link(workspace, name, place, changes)?;
            (changes, linking.kept)
        }
        None => (changes, Vec::new()),
    };
    Ok(Planned {
        changes,
        next,
        created,
        kept,
    })
}

type Custom = (Vec<(String, Contents)>, Vec<String>, Option<String>);

fn custom(
    workspace: &Workspace,
    generator: &Generator,
    values: &BTreeMap<String, String>,
    folder: Option<&str>,
) -> Result<Custom, Failed> {
    let projects: Vec<Project> = workspace
        .packages
        .iter()
        .map(|package| Project {
            name: package.name.clone(),
            path: package.path.to_string(),
            dependencies: package
                .ranges
                .iter()
                .map(|(name, _)| name.clone())
                .collect(),
            module_kind: module_kind(&workspace.root.join(package.path.as_str())),
        })
        .collect();
    let repository = Repository {
        root: workspace.root.display().to_string(),
        package_manager: workspace.package_manager.program().to_owned(),
        axle_version: env!("CARGO_PKG_VERSION").to_owned(),
    };
    let Some(kind) = generator.creates else {
        let destination = generator.destination(values, &projects, folder)?;
        set_up_already(workspace, generator, &destination)?;
        return Ok((
            generator.files(values, &projects, &repository, folder)?,
            generator.next(values, &projects)?,
            None,
        ));
    };
    let place = project_folder(workspace, generator, kind, values, folder)?;
    let files = generator.files(values, &projects, &repository, Some(&place))?;
    let mut next = vec![format!(
        "Run {} install to link it into the workspace.",
        workspace.package_manager.program()
    )];
    next.extend(generator.next(values, &projects)?);
    Ok((files, next, Some(place)))
}

fn module_kind(folder: &Path) -> String {
    fs::read_to_string(folder.join(MANIFEST))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|manifest| manifest["type"].as_str().map(str::to_owned))
        .filter(|kind| kind == "module")
        .unwrap_or_else(|| "commonjs".to_owned())
}

fn changes(
    workspace: &Workspace,
    chosen: &Chosen,
    files: Vec<(String, Contents)>,
) -> Result<Vec<Change>, Failed> {
    let mut seen = BTreeSet::new();
    let mut changes = Vec::new();
    for (file, contents) in files {
        if !seen.insert(file.to_lowercase()) {
            return Err(Failed::new(
                "generator-has-a-mistake",
                &format!("generator {} writes {file} twice", chosen.name()),
                "Give each of its files a different name, then run axle generate again.",
            ));
        }
        let after = match contents {
            Contents::Missing(_) if workspace.root.join(&file).symlink_metadata().is_ok() => {
                continue;
            }
            Contents::Text(after) | Contents::Missing(after) => after,
            Contents::Json(merged) => {
                let merged = aligned(workspace, &file, merged);
                if let Some(change) = merge(workspace, chosen, &file, &merged)? {
                    changes.push(change);
                }
                continue;
            }
            Contents::Update(after) => {
                let before = fs::read_to_string(workspace.root.join(&file)).ok();
                if before.as_deref() != Some(after.as_str()) {
                    changes.push(Change {
                        file,
                        before,
                        after,
                    });
                }
                continue;
            }
        };
        if Path::new(&file).file_name() == Some(GITIGNORE.as_ref()) {
            if let Some(change) = ignored(workspace, &file, after)? {
                changes.push(change);
            }
            continue;
        }
        if workspace.root.join(&file).symlink_metadata().is_ok() {
            return Err(Failed::new(
                "generated-file-exists",
                &format!("{file} is already there"),
                "axle generate never overwrites a file. Move or delete it, or give other values, then run axle generate again. Nothing was written.",
            ));
        }
        changes.push(Change {
            file,
            before: None,
            after,
        });
    }
    Ok(changes)
}

fn ignored(workspace: &Workspace, file: &str, lines: String) -> Result<Option<Change>, Failed> {
    let before = match fs::read_to_string(workspace.root.join(file)) {
        Ok(before) => before,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(Some(Change {
                file: file.to_owned(),
                before: None,
                after: lines,
            }));
        }
        Err(error) => {
            return Err(Failed::new(
                "generated-file-exists",
                &format!("{file} is already there and couldn't be read: {error}"),
                "Check the file's permissions, then run axle generate again. Nothing was written.",
            ));
        }
    };
    let kept: BTreeSet<&str> = before.lines().map(str::trim).collect();
    let missing: Vec<&str> = lines
        .lines()
        .filter(|line| !line.trim().is_empty() && !kept.contains(line.trim()))
        .collect();
    if missing.is_empty() {
        return Ok(None);
    }
    let mut after = before.clone();
    if !after.is_empty() && !after.ends_with('\n') {
        after.push('\n');
    }
    for line in missing {
        after.push_str(line);
        after.push('\n');
    }
    Ok(Some(Change {
        file: file.to_owned(),
        before: Some(before),
        after,
    }))
}

fn texts(files: Vec<(String, String)>) -> Vec<(String, Contents)> {
    files
        .into_iter()
        .map(|(file, text)| (file, Contents::Text(text)))
        .collect()
}

fn set_up_already(
    workspace: &Workspace,
    generator: &Generator,
    destination: &str,
) -> Result<(), Failed> {
    let place = if destination.is_empty() {
        "the repository's root"
    } else {
        destination
    };
    if let Some(conflict) = generator.conflicts.iter().find(|conflict| {
        axle_generate::inside(destination, conflict)
            .is_some_and(|file| workspace.root.join(file).exists())
    }) {
        return Err(Failed::new(
            "already-set-up",
            &format!(
                "{place} already has {conflict}, so generator {} would clash with it",
                generator.name
            ),
            format!(
                "Keep what {place} has, or delete {conflict} first and run the generator again. Nothing was written."
            ),
        ));
    }
    let manifest = fs::read_to_string(workspace.root.join(destination).join(MANIFEST))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let Some(dependency) = generator
        .conflicting_dependencies
        .iter()
        .find(|dependency| {
            manifest.as_ref().is_some_and(|manifest| {
                ["dependencies", "devDependencies"]
                    .iter()
                    .any(|kind| manifest[kind].get(dependency.as_str()).is_some())
            })
        })
    else {
        return Ok(());
    };
    Err(Failed::new(
        "already-set-up",
        &format!(
            "{place} already uses {dependency}, so generator {} would clash with it",
            generator.name
        ),
        format!(
            "Keep what {place} has, or take {dependency} out of its {MANIFEST} first and run the generator again. Nothing was written."
        ),
    ))
}

fn unused_name<'a>(
    workspace: &Workspace,
    generator: &str,
    values: &'a BTreeMap<String, String>,
) -> Result<&'a str, Failed> {
    let name = values.get(NAME).map_or("", String::as_str);
    if workspace
        .packages
        .iter()
        .any(|package| package.name == name)
    {
        return Err(Error::Invalid {
            generator: generator.to_owned(),
            variable: NAME.to_owned(),
            value: name.to_owned(),
            reason: "a package with that name is already in the workspace".to_owned(),
        }
        .into());
    }
    Ok(name)
}

fn project_folder(
    workspace: &Workspace,
    generator: &Generator,
    creates: Creates,
    values: &BTreeMap<String, String>,
    folder: Option<&str>,
) -> Result<String, Failed> {
    let name = unused_name(workspace, &generator.name, values)?;
    let preferred = match creates {
        Creates::App => APPS,
        Creates::Package => PACKAGES,
    };
    new_folder(workspace, name, folder, preferred, &generator.name)
}

fn aligned(workspace: &Workspace, file: &str, mut merged: Value) -> Value {
    if file != "package.json" && !file.ends_with("/package.json") {
        return merged;
    }
    let ranges = tooling::ranges(workspace);
    for field in ["dependencies", "devDependencies"] {
        let Some(Value::Object(dependencies)) = merged.get_mut(field) else {
            continue;
        };
        for (name, range) in dependencies.iter_mut() {
            if let Some((_, used)) = ranges.iter().find(|(found, _)| found == name) {
                *range = Value::String(used.clone());
            }
        }
    }
    merged
}

fn merge(
    workspace: &Workspace,
    chosen: &Chosen,
    file: &str,
    merged: &Value,
) -> Result<Option<Change>, Failed> {
    let mistake = |reason: String| {
        Failed::new(
            "generator-has-a-mistake",
            &format!("generator {} adds to {file}, which {reason}", chosen.name()),
            "Fix the file, then run axle generate again. Nothing was written.",
        )
    };
    let before = match fs::read_to_string(workspace.root.join(file)) {
        Ok(before) => before,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(Some(Change {
                file: file.to_owned(),
                before: None,
                after: json_file(file, merged),
            }));
        }
        Err(error) => return Err(mistake(format!("couldn't be read: {error}"))),
    };
    let root = CstRootNode::parse(&before, &ParseOptions::default())
        .map_err(|error| mistake(format!("has a mistake: {}", error.kind())))?;
    let object = root
        .object_value()
        .ok_or_else(|| mistake("doesn't hold a JSON object".to_owned()))?;
    if let Value::Object(entries) = merged {
        added(&object, entries);
    }
    let after = root.to_string();
    Ok((after != before).then(|| Change {
        file: file.to_owned(),
        before: Some(before),
        after,
    }))
}

fn added(object: &CstObject, entries: &serde_json::Map<String, Value>) {
    for (key, value) in entries {
        match (object.get(key), value) {
            (None, value) => {
                let names: Vec<String> = object
                    .properties()
                    .iter()
                    .filter_map(|property| property.name()?.decoded_value().ok())
                    .collect();
                if names.is_sorted() {
                    let at = names.partition_point(|name| name.as_str() < key.as_str());
                    object.insert(at, key, input(value));
                } else {
                    object.append(key, input(value));
                }
            }
            (Some(property), Value::Object(inner)) => {
                if let Some(nested) = property.object_value() {
                    added(&nested, inner);
                }
            }
            (Some(_), _) => {}
        }
    }
}

fn input(value: &Value) -> CstInputValue {
    match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(value) => CstInputValue::Bool(*value),
        Value::Number(value) => CstInputValue::Number(value.to_string()),
        Value::String(value) => CstInputValue::String(value.clone()),
        Value::Array(values) => CstInputValue::Array(values.iter().map(input).collect()),
        Value::Object(entries) => CstInputValue::Object(
            entries
                .iter()
                .map(|(key, value)| (key.clone(), input(value)))
                .collect(),
        ),
    }
}

fn relocated(
    chosen: &Chosen,
    files: Vec<(String, String)>,
    folder: Option<&str>,
) -> Result<Vec<(String, String)>, Failed> {
    let Some(folder) = folder else {
        return Ok(files);
    };
    files
        .into_iter()
        .map(|(file, text)| {
            axle_generate::inside(folder, &file)
                .map(|file| (file, text))
                .ok_or_else(|| {
                    Failed::from(Error::Outside {
                        generator: chosen.name().to_owned(),
                        file: format!("{folder}/{file}"),
                    })
                })
        })
        .collect()
}

fn repository_generators(config: &Config) -> Result<Vec<(String, PathBuf)>, Failed> {
    config
        .generators
        .iter()
        .map(|entry| {
            if BUILT_IN.contains(&entry.name.as_str()) || entry.name.contains(PLUGIN) {
                return Err(Failed::new(
                    "generator-has-a-mistake",
                    &format!(
                        "axle.toml can't name a generator {}, which is built in or has a {PLUGIN}",
                        entry.name
                    ),
                    "Rename it under [generators] in axle.toml.",
                ));
            }
            Ok((entry.name.clone(), entry.folder.clone()))
        })
        .collect()
}

fn plugin_generators(
    workspace: &Workspace,
    config: &Config,
    plugin: &str,
) -> Result<Vec<(String, PathBuf)>, Failed> {
    let Some(entry) = config.plugins.iter().find(|entry| entry.name == plugin) else {
        return Ok(Vec::new());
    };
    let located = plugins::plugin(&workspace.root, entry)?;
    let (manifest, _) = Manifest::read(&entry.name, &located.folder)?;
    let Some(folder) = manifest.generators else {
        return Ok(Vec::new());
    };
    let folder = axle_generate::inside("", &folder)
        .map(|folder| located.folder.join(folder))
        .ok_or_else(|| {
            Failed::from(axle_plugin::Error::BadManifest {
                plugin: entry.name.clone(),
                reason: "generators must be a folder inside the plugin".to_owned(),
            })
        })?;
    let mut found: Vec<(String, PathBuf)> = fs::read_dir(&folder)
        .map_err(|error| {
            Failed::from(axle_plugin::Error::BadManifest {
                plugin: entry.name.clone(),
                reason: format!(
                    "couldn't list its generators in {}: {error}",
                    folder.display()
                ),
            })
        })?
        .flatten()
        .filter(|generator| generator.path().join(DEFINITION).is_file())
        .map(|generator| {
            (
                format!(
                    "{}{PLUGIN}{}",
                    entry.name,
                    generator.file_name().to_string_lossy()
                ),
                generator.path(),
            )
        })
        .collect();
    found.sort();
    Ok(found)
}

pub fn new_folder(
    workspace: &Workspace,
    name: &str,
    given: Option<&str>,
    preferred: &str,
    generator: &str,
) -> Result<String, Failed> {
    let base = name.rsplit('/').next().unwrap_or(name);
    if let Some(given) = given {
        let given = given.trim_end_matches('/');
        let patterns: Vec<&str> = workspace.patterns.iter().map(String::as_str).collect();
        let unlisted = axle_generate::inside("", given).is_some_and(|folder| {
            !Matcher::new(patterns.iter().copied()).is_ok_and(|matcher| matcher.matches(&folder))
        });
        if !patterns.is_empty() && unlisted {
            return Err(Failed::new(
                "generator-variable-invalid",
                &format!(
                    "\"{given}\" can't be the folder for generator {generator}: it isn't in a folder the workspace lists; add it to the workspace first"
                ),
                format!(
                    "Give another folder with --folder <folder>, such as {preferred}/{base}. Nothing was written."
                ),
            ));
        }
        return Ok(given.to_owned());
    }
    let parents: Vec<&str> = workspace
        .patterns
        .iter()
        .filter_map(|pattern| pattern.strip_suffix("/*"))
        .filter(|parent| !parent.starts_with('!') && !parent.contains(['*', '?', '[', '{']))
        .collect();
    let parent = parents
        .iter()
        .find(|parent| **parent == preferred)
        .or_else(|| parents.first())
        .ok_or_else(|| {
            Failed::new(
                "generator-variable-missing",
                &format!(
                    "generator {generator} needs a folder, and the workspace lists no folder such as {preferred}/*"
                ),
                "Give one with --folder.",
            )
        })?;
    Ok(format!("{parent}/{base}"))
}

pub fn relocation(
    workspace: &Workspace,
    chosen: &Chosen,
    values: &BTreeMap<String, String>,
    folder: Option<&str>,
) -> Result<relocate::Relocation, Failed> {
    let name = values.get(NAME).map_or("", String::as_str);
    if matches!(chosen, Chosen::Move) {
        relocate::plan_move(workspace, name, folder)
    } else {
        relocate::plan_remove(workspace, name)
    }
}

#[must_use]
pub fn suggested_folder(workspace: &Workspace, chosen: &Chosen, name: &str) -> Option<String> {
    let preferred = match chosen {
        Chosen::Package => PACKAGES,
        Chosen::App => APPS,
        Chosen::Move => {
            return workspace
                .packages
                .iter()
                .find(|package| package.name == name)
                .map(|package| package.path.to_string());
        }
        Chosen::Ci | Chosen::Remove | Chosen::Custom(_) => return None,
    };
    let base = name.rsplit('/').next().unwrap_or(name);
    Some(
        new_folder(workspace, name, None, preferred, chosen.name())
            .unwrap_or_else(|_| format!("{preferred}/{base}")),
    )
}

fn tsconfig(shared: &Shared) -> String {
    let mut options = json!({
        "target": "es2022",
        "module": "nodenext",
        "declaration": true,
        "outDir": "dist",
        "rootDir": "src",
    });
    let mut tsconfig = json!({});
    if let Some(name) = shared.typescript() {
        tsconfig["extends"] = json!(format!("{name}/{TSCONFIG_BASE}"));
    } else {
        options["strict"] = json!(true);
        options["skipLibCheck"] = json!(true);
    }
    tsconfig["compilerOptions"] = options;
    tsconfig["include"] = json!(["src"]);
    pretty(&tsconfig)
}

fn package(
    workspace: &Workspace,
    values: &BTreeMap<String, String>,
    folder: Option<&str>,
    preferred: &str,
    generator: &str,
) -> Result<Vec<(String, String)>, Failed> {
    let name = unused_name(workspace, generator, values)?;
    let folder = new_folder(workspace, name, folder, preferred, generator)?;
    let in_folder = |file: &str| {
        axle_generate::inside(&folder, file).ok_or_else(|| {
            Failed::from(Error::Outside {
                generator: generator.to_owned(),
                file: format!("{folder}/{file}"),
            })
        })
    };
    let ranges = tooling::ranges(workspace);
    let range = |dependency: &str| {
        ranges
            .iter()
            .find(|(found, _)| found == dependency)
            .map(|(_, range)| range.clone())
    };
    let shared = Shared::of(workspace);
    let typescript = range(TYPESCRIPT).or_else(|| {
        shared
            .typescript()
            .map(|_| tooling::version(TYPESCRIPT).to_owned())
    });
    let linked = tooling::linked(
        &shared,
        typescript.is_some(),
        None,
        folder.split('/').count(),
    )?;
    let app = preferred == APPS;
    let manifest = new_manifest(
        workspace,
        name,
        typescript.is_some(),
        app,
        &linked,
        |tool| {
            if tool == TYPESCRIPT {
                typescript.clone()
            } else {
                range(tool)
            }
        },
    );
    let mut files = vec![(MANIFEST, json_file(MANIFEST, &manifest))];
    files.push((
        "README.md",
        format!("# {name}\n\nBuild it with `axle run build --filter {name}`.\n"),
    ));
    if typescript.is_some() {
        files.push(("tsconfig.json", tsconfig(&shared)));
        files.push((
            "tsconfig.build.json",
            pretty(&json!({
                "extends": "./tsconfig.json",
                "exclude": ["src/**/*.test.*", "src/**/*.spec.*"],
            })),
        ));
    }
    files.extend(linked.files);
    let source = if typescript.is_some() {
        "src/index.ts"
    } else {
        "src/index.js"
    };
    files.push((source, format!("export const name = '{name}'\n")));
    files
        .into_iter()
        .map(|(file, text)| Ok((in_folder(file)?, text)))
        .collect()
}

fn new_manifest(
    workspace: &Workspace,
    name: &str,
    typescript: bool,
    app: bool,
    linked: &Linked,
    range: impl Fn(&str) -> Option<String>,
) -> Value {
    let link = tooling::link(workspace.package_manager, &workspace.root);
    let mut scripts = serde_json::Map::new();
    let mut development = serde_json::Map::new();
    scripts.insert(
        "build".to_owned(),
        json!(if typescript {
            "tsc -p tsconfig.build.json"
        } else {
            "node --check src/index.js"
        }),
    );
    if app {
        let source = if typescript {
            "src/index.ts"
        } else {
            "src/index.js"
        };
        let built = if typescript { "dist/index.js" } else { source };
        scripts.insert("dev".to_owned(), json!(format!("node --watch {source}")));
        scripts.insert("start".to_owned(), json!(format!("node {built}")));
    }
    for (name, script) in &linked.scripts {
        scripts.insert((*name).to_owned(), json!(script));
    }
    for name in &linked.links {
        development.insert(name.clone(), json!(link));
    }
    for tool in linked
        .tools
        .iter()
        .copied()
        .chain(typescript.then_some(TYPESCRIPT))
    {
        if let Some(range) = range(tool) {
            development.insert(tool.to_owned(), json!(range));
        }
    }
    let mut manifest = json!({
        "name": name,
        "version": "0.0.0",
        "private": true,
        "type": "module",
    });
    if !app {
        manifest["exports"] = if typescript {
            json!({ ".": { "types": "./src/index.ts", "development": "./src/index.ts", "default": "./dist/index.js" } })
        } else {
            json!("./src/index.js")
        };
    }
    manifest["scripts"] = Value::Object(scripts);
    if !development.is_empty() {
        development.sort_keys();
        manifest["devDependencies"] = Value::Object(development);
    }
    manifest
}
