use std::path::Path;

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

use super::Error;

pub(super) const FILE: &str = "package.json";

const OBJECT_SHAPE: &str = "the value must be an object, such as { \"name\": \"value\" }";
const TEXT_SHAPE: &str = "the value must be text in quotes";
pub(super) const FILE_SHAPE: &str =
    "the file must hold an object, such as { \"name\": \"my-package\" }";
const PNPM_SHAPE: &str = "\"packages\" must be a list of folder patterns, such as - packages/*";
const PNPM_FILE_SHAPE: &str = "the file must hold settings with names, such as a \"packages\" list";
const WORKSPACES_SHAPE: &str = "\"workspaces\" must be a list of folder patterns, such as [\"packages/*\"], or an object with a \"packages\" list";
const PACKAGE_MANAGER_SHAPE: &str = "\"devEngines.packageManager\" must be an object with a \"name\", such as { \"name\": \"pnpm\" }, or a list of them";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Manifest {
    #[serde(default, deserialize_with = "text")]
    pub(super) name: Option<String>,
    #[serde(default, deserialize_with = "object")]
    pub(super) scripts: Map<String, Value>,
    #[serde(default, deserialize_with = "object")]
    pub(super) dependencies: Map<String, Value>,
    #[serde(default, deserialize_with = "object")]
    pub(super) dev_dependencies: Map<String, Value>,
    #[serde(default, deserialize_with = "object")]
    pub(super) optional_dependencies: Map<String, Value>,
    #[serde(default, deserialize_with = "object")]
    pub(super) peer_dependencies: Map<String, Value>,
    #[serde(default, deserialize_with = "workspace_patterns")]
    pub(super) workspaces: Option<Vec<String>>,
    #[serde(default, deserialize_with = "text")]
    pub(super) package_manager: Option<String>,
    #[serde(default, deserialize_with = "engine_names")]
    pub(super) dev_engines: Vec<String>,
}

impl Manifest {
    pub(super) fn script_names(&self) -> Vec<String> {
        self.scripts.keys().cloned().collect()
    }

    pub(super) fn ranges(&self) -> Vec<(String, String)> {
        [
            &self.dependencies,
            &self.dev_dependencies,
            &self.optional_dependencies,
        ]
        .into_iter()
        .flatten()
        .filter_map(|(name, range)| Some((name.clone(), range.as_str()?.to_owned())))
        .collect()
    }

    pub(super) fn declared_package_managers(&self) -> Vec<&str> {
        self.dev_engines
            .iter()
            .map(String::as_str)
            .chain(self.package_manager.as_deref())
            .collect()
    }
}

fn object<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Map<String, Value>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Object(object) => Ok(object),
        _ => Err(D::Error::custom(OBJECT_SHAPE)),
    }
}

fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text)),
        _ => Err(D::Error::custom(TEXT_SHAPE)),
    }
}

fn strings(value: Value, shape: &'static str) -> Result<Vec<String>, &'static str> {
    match value {
        Value::Null => Ok(Vec::new()),
        Value::Array(items) => items
            .into_iter()
            .map(|item| match item {
                Value::String(text) => Ok(text),
                _ => Err(shape),
            })
            .collect(),
        _ => Err(shape),
    }
}

fn workspace_patterns<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<String>>, D::Error> {
    let patterns = match Value::deserialize(deserializer)? {
        Value::Null => return Ok(None),
        Value::Object(mut object) => strings(
            object.remove("packages").unwrap_or(Value::Null),
            WORKSPACES_SHAPE,
        ),
        other => strings(other, WORKSPACES_SHAPE),
    };
    patterns.map(Some).map_err(D::Error::custom)
}

fn engine_names<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    let name = |engine: Value| match engine {
        Value::Object(mut object) => match object.remove("name") {
            Some(Value::String(name)) => Ok(name),
            _ => Err(D::Error::custom(PACKAGE_MANAGER_SHAPE)),
        },
        _ => Err(D::Error::custom(PACKAGE_MANAGER_SHAPE)),
    };
    let engines = match Value::deserialize(deserializer)? {
        Value::Object(mut object) => object.remove("packageManager").unwrap_or(Value::Null),
        _ => return Err(D::Error::custom(OBJECT_SHAPE)),
    };
    match engines {
        Value::Null => Ok(Vec::new()),
        Value::Array(engines) => engines.into_iter().map(name).collect(),
        engine => name(engine).map(|name| vec![name]),
    }
}

fn pnpm_patterns<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    strings(Value::deserialize(deserializer)?, PNPM_SHAPE).map_err(D::Error::custom)
}

#[derive(Deserialize)]
pub(super) struct PnpmWorkspace {
    #[serde(default, deserialize_with = "pnpm_patterns")]
    pub(super) packages: Vec<String>,
}

fn read(path: &Path, shown: &str) -> Result<String, Error> {
    std::fs::read_to_string(path).map_err(|error| Error::Read {
        file: Some(shown.to_owned()),
        reason: error.to_string(),
    })
}

pub(super) fn read_json<T: DeserializeOwned>(path: &Path, shown: &str) -> Result<T, Error> {
    let text = read(path, shown)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let is_object = text.trim_start().starts_with('{');
    let parsed = serde_json::from_str(text).and_then(|value| {
        if is_object {
            Ok(value)
        } else {
            Err(serde_json::Error::custom(FILE_SHAPE))
        }
    });
    parsed.map_err(|error| {
        let (line, column) = (error.line(), error.column());
        let reason = if error.is_eof() {
            "the file ends too early, so a closing } or ] is probably missing".to_owned()
        } else if error.is_data() && !is_object {
            FILE_SHAPE.to_owned()
        } else {
            without_suffix(
                &error.to_string(),
                &format!(" at line {line} column {column}"),
            )
        };
        Error::Parse {
            file: shown.to_owned(),
            line,
            column: column.max(1),
            reason,
        }
    })
}

pub(super) fn read_yaml<T: DeserializeOwned>(path: &Path, shown: &str) -> Result<T, Error> {
    let text = read(path, shown)?;
    serde_saphyr::from_str(&text).map_err(|error| {
        let (line, column) = error.location().map_or((0, 0), |location| {
            (to_usize(location.line()), to_usize(location.column()))
        });
        let full = error.render_with_options(serde_saphyr::render_options! {
            formatter: &serde_saphyr::UserMessageFormatter,
            snippets: serde_saphyr::SnippetMode::Off,
        });
        let reason = without_suffix(&full, &format!(" at line {line}, column {column}"));
        Error::Parse {
            file: shown.to_owned(),
            line,
            column,
            reason: if reason == "expected mapping start" {
                PNPM_FILE_SHAPE.to_owned()
            } else {
                reason
            },
        }
    })
}

fn without_suffix(message: &str, suffix: &str) -> String {
    message.strip_suffix(suffix).unwrap_or(message).to_owned()
}

fn to_usize(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}
