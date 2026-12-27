mod error;
mod script;
mod template;
mod variable;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use crate::error::Error;
pub use crate::script::LIMIT;
pub use crate::template::render;
use crate::variable::VariableFile;
pub use crate::variable::{Choices, Condition, Kind, NO, Variable, YES, joined, split};

pub const DEFINITION: &str = "generator.toml";
const FILES: &str = "files";
const SCRIPTS: [&str; 3] = ["generator.ts", "generator.mjs", "generator.js"];
const TEMPLATE: &str = ".template";
const NAME: &str = "name";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contents {
    Text(String),
    Json(Value),
    Missing(String),
    Update(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Creates {
    App,
    Package,
}

impl Creates {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Package => "package",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Project {
    pub name: String,
    pub path: String,
    pub dependencies: Vec<String>,
    #[serde(rename = "type")]
    pub module_kind: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub root: String,
    pub package_manager: String,
    pub axle_version: String,
}

#[derive(Debug, Clone)]
pub struct Generator {
    pub name: String,
    pub folder: PathBuf,
    pub description: String,
    pub variables: Vec<Variable>,
    pub creates: Option<Creates>,
    pub conflicts: Vec<String>,
    pub conflicting_dependencies: Vec<String>,
    destination: String,
    next: Vec<String>,
    source: Source,
}

#[derive(Debug, Clone)]
enum Source {
    Templates(PathBuf),
    Script(PathBuf),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DefinitionFile {
    #[serde(default)]
    description: String,
    #[serde(default)]
    destination: String,
    creates: Option<Creates>,
    #[serde(default)]
    conflicts: Vec<String>,
    #[serde(default, rename = "conflictingDependencies")]
    conflicting_dependencies: Vec<String>,
    #[serde(default)]
    next: Vec<String>,
    #[serde(default)]
    variables: BTreeMap<String, VariableFile>,
}

impl Generator {
    pub fn read(name: &str, folder: &Path) -> Result<Self, Error> {
        let mistake = |file: &str, reason: String| Error::Mistake {
            generator: name.to_owned(),
            file: file.to_owned(),
            reason,
        };
        let text = fs::read_to_string(folder.join(DEFINITION)).map_err(|error| {
            mistake(
                DEFINITION,
                format!("couldn't read it in {}: {error}", folder.display()),
            )
        })?;
        let mut definition: DefinitionFile = toml::from_str(&text)
            .map_err(|error| mistake(DEFINITION, error.message().to_owned()))?;
        let variables: Vec<Variable> = ordered(&text)
            .into_iter()
            .filter_map(|variable| {
                definition
                    .variables
                    .remove(&variable)
                    .map(|file| Variable::read(variable, file))
            })
            .collect::<Result<_, _>>()
            .map_err(|reason| mistake(DEFINITION, reason))?;
        conditions(&variables).map_err(|reason| mistake(DEFINITION, reason))?;
        let creates = definition.creates;
        if creates.is_some() && !definition.destination.is_empty() {
            return Err(mistake(
                DEFINITION,
                "it creates a project, which goes in its own folder, so it can't have a destination".to_owned(),
            ));
        }
        if creates.is_some()
            && !variables
                .iter()
                .any(|variable| variable.name == NAME && variable.kind == Kind::Text)
        {
            return Err(mistake(
                DEFINITION,
                format!("it creates a project, so it needs a text variable named {NAME} for it"),
            ));
        }
        let files = folder.join(FILES);
        let scripts: Vec<PathBuf> = SCRIPTS
            .iter()
            .map(|script| folder.join(script))
            .filter(|script| script.is_file())
            .collect();
        let source = match (files.is_dir(), scripts.as_slice()) {
            (true, []) => Source::Templates(files),
            (false, [script]) => Source::Script(script.clone()),
            (false, []) => {
                return Err(mistake(
                    DEFINITION,
                    format!(
                        "it needs a {FILES} folder of templates or a {} next to it",
                        SCRIPTS[0]
                    ),
                ));
            }
            _ => {
                return Err(mistake(
                    DEFINITION,
                    format!(
                        "it has more than one of {FILES}, {}; keep one",
                        SCRIPTS.join(", ")
                    ),
                ));
            }
        };
        Ok(Self {
            name: name.to_owned(),
            folder: folder.to_path_buf(),
            description: definition.description,
            variables,
            creates,
            conflicts: definition.conflicts,
            conflicting_dependencies: definition.conflicting_dependencies,
            destination: definition.destination,
            next: definition.next,
            source,
        })
    }

    pub fn files(
        &self,
        values: &BTreeMap<String, String>,
        projects: &[Project],
        repository: &Repository,
        folder: Option<&str>,
    ) -> Result<Vec<(String, Contents)>, Error> {
        let destination = self.destination(values, projects, folder)?;
        let made = match &self.source {
            Source::Templates(files) => self
                .templates(files, values, projects)?
                .into_iter()
                .map(|(path, text)| (path, Contents::Text(text)))
                .collect(),
            Source::Script(script) => {
                script::run(&self.folder, script, values, projects, repository).map_err(
                    |failure| Error::Failed {
                        generator: self.name.clone(),
                        reason: failure.reason,
                        output: failure.output,
                    },
                )?
            }
        };
        made.into_iter()
            .map(|(path, contents)| {
                inside(&destination, &path)
                    .map(|path| (path, contents))
                    .ok_or_else(|| Error::Outside {
                        generator: self.name.clone(),
                        file: format!("{destination}/{path}"),
                    })
            })
            .collect()
    }

    pub fn destination(
        &self,
        values: &BTreeMap<String, String>,
        projects: &[Project],
        folder: Option<&str>,
    ) -> Result<String, Error> {
        match folder {
            Some(folder) => Ok(folder.to_owned()),
            None => render(&self.destination, values, projects).map_err(|reason| Error::Mistake {
                generator: self.name.clone(),
                file: DEFINITION.to_owned(),
                reason: format!("destination, {reason}"),
            }),
        }
    }

    pub fn next(
        &self,
        values: &BTreeMap<String, String>,
        projects: &[Project],
    ) -> Result<Vec<String>, Error> {
        self.next
            .iter()
            .map(|line| {
                render(line, values, projects).map_err(|reason| Error::Mistake {
                    generator: self.name.clone(),
                    file: DEFINITION.to_owned(),
                    reason: format!("next, {reason}"),
                })
            })
            .collect()
    }

    fn templates(
        &self,
        files: &Path,
        values: &BTreeMap<String, String>,
        projects: &[Project],
    ) -> Result<Vec<(String, String)>, Error> {
        let mut found = Vec::new();
        listed(files, "", &mut found).map_err(|reason| Error::Mistake {
            generator: self.name.clone(),
            file: FILES.to_owned(),
            reason,
        })?;
        found
            .into_iter()
            .map(|(relative, path)| {
                let mistake = |reason: String| Error::Mistake {
                    generator: self.name.clone(),
                    file: format!("{FILES}/{relative}"),
                    reason,
                };
                let text = fs::read_to_string(&path)
                    .map_err(|error| mistake(format!("couldn't read it as text: {error}")))?;
                let name = relative.strip_suffix(TEMPLATE).unwrap_or(&relative);
                let name = render(name, values, projects)
                    .map_err(|reason| mistake(format!("its name, {reason}")))?;
                let contents = render(&text, values, projects).map_err(mistake)?;
                Ok((name, contents))
            })
            .collect()
    }
}

fn conditions(variables: &[Variable]) -> Result<(), String> {
    for (at, variable) in variables.iter().enumerate() {
        for condition in &variable.when {
            let Some(earlier) = variables[..at]
                .iter()
                .find(|earlier| earlier.name == condition.variable)
            else {
                return Err(format!(
                    "variables.{}.when names {}, which isn't a variable listed before it",
                    variable.name, condition.variable
                ));
            };
            let possible: Vec<String> = match (earlier.kind, &earlier.choices) {
                (Kind::YesNo, _) => vec![YES.to_owned(), NO.to_owned()],
                (_, Some(Choices::Listed(listed))) => listed.clone(),
                _ => continue,
            };
            if let Some(impossible) = condition
                .values
                .iter()
                .find(|value| !possible.contains(value))
            {
                return Err(format!(
                    "variables.{}.when.{} can't be {impossible}; it's one of {}",
                    variable.name,
                    condition.variable,
                    possible.join(", ")
                ));
            }
        }
    }
    Ok(())
}

fn ordered(text: &str) -> Vec<String> {
    text.parse::<toml_edit::DocumentMut>()
        .ok()
        .and_then(|document| {
            document
                .get("variables")
                .and_then(toml_edit::Item::as_table_like)
                .map(|table| table.iter().map(|(name, _)| name.to_owned()).collect())
        })
        .unwrap_or_default()
}

fn listed(folder: &Path, prefix: &str, found: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let mut entries = fs::read_dir(folder)
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(|error| format!("couldn't list {}: {error}", folder.display()))?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = format!("{prefix}{name}");
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            listed(&entry.path(), &format!("{relative}/"), found)?;
        } else {
            found.push((relative, entry.path()));
        }
    }
    Ok(())
}

#[must_use]
pub fn inside(destination: &str, path: &str) -> Option<String> {
    let mut kept = Vec::new();
    for part in [destination, path]
        .into_iter()
        .flat_map(|part| part.split(['/', '\\']))
    {
        match part {
            "" | "." => {}
            part if forbidden(part) => return None,
            part => kept.push(part),
        }
    }
    (!kept.is_empty()
        && !path
            .split(['/', '\\'])
            .all(|part| part.is_empty() || part == "."))
    .then(|| kept.join("/"))
}

fn forbidden(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
        || (stem.chars().count() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|character: char| {
                character.is_ascii_digit() || "¹²³".contains(character)
            }));
    let short = part.char_indices().any(|(at, character)| {
        character == '~' && part[at + 1..].starts_with(|next: char| next.is_ascii_digit())
    });
    part == ".."
        || part.eq_ignore_ascii_case(".git")
        || part.ends_with(['.', ' '])
        || part.contains(|character: char| character.is_control() || "<>:\"|?*".contains(character))
        || device
        || short
}
