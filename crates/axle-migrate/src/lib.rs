use serde_json::{Map, Value};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Key, Table};

const RENAMED: [(&str, &str); 2] = [
    ("env", "globalEnv"),
    ("passThroughEnv", "globalPassThroughEnv"),
];
const PLUGINS: &str = "plugins";
const OWN_KEYS: [&str; 3] = ["source", "hash", "timeout"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migrated {
    pub text: String,
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginTable {
    pub name: String,
    pub source: String,
    pub hash: Option<String>,
    pub timeout: Option<u64>,
    pub settings: Map<String, Value>,
}

pub fn settings(text: &str) -> Result<Migrated, String> {
    let mut document = parsed(text)?;
    let mut changes = Vec::new();
    for (old, new) in RENAMED {
        if renamed(document.as_table_mut(), old, new)? {
            changes.push(format!("{old} at the root is now {new}"));
        }
    }
    Ok(Migrated {
        text: document.to_string(),
        changes,
    })
}

pub fn plugins(text: &str) -> Result<Vec<PluginTable>, String> {
    let document: toml::Table = toml::from_str(text).map_err(|error| error.message().to_owned())?;
    let Some(plugins) = document.get(PLUGINS) else {
        return Ok(Vec::new());
    };
    let plugins = plugins
        .as_table()
        .ok_or_else(|| format!("{PLUGINS} must be a table"))?;
    plugins
        .iter()
        .map(|(name, table)| {
            let table = table
                .as_table()
                .ok_or_else(|| format!("{PLUGINS}.{name} must be a table"))?;
            let source = table
                .get("source")
                .and_then(toml::Value::as_str)
                .ok_or_else(|| format!("{PLUGINS}.{name} needs a source"))?;
            let settings = table
                .iter()
                .filter(|(key, _)| !OWN_KEYS.contains(&key.as_str()))
                .map(|(key, value)| {
                    serde_json::to_value(value)
                        .map(|value| (key.clone(), value))
                        .map_err(|error| error.to_string())
                })
                .collect::<Result<_, _>>()?;
            Ok(PluginTable {
                name: name.clone(),
                source: source.to_owned(),
                hash: table
                    .get("hash")
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned),
                timeout: table
                    .get("timeout")
                    .and_then(toml::Value::as_integer)
                    .and_then(|timeout| u64::try_from(timeout).ok()),
                settings,
            })
        })
        .collect()
}

pub fn with_plugin_settings(
    text: &str,
    plugin: &PluginTable,
    settings: &Map<String, Value>,
) -> Result<String, String> {
    let mut document = parsed(text)?;
    let table = document
        .get_mut(PLUGINS)
        .and_then(Item::as_table_like_mut)
        .and_then(|plugins| plugins.get_mut(&plugin.name))
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| format!("{PLUGINS}.{} must be a table", plugin.name))?;
    if let Some(own) = settings.keys().find(|key| OWN_KEYS.contains(&key.as_str())) {
        return Err(format!(
            "the plugin's settings can't have {own}, which Axle keeps for itself"
        ));
    }
    let dropped: Vec<String> = table
        .iter()
        .map(|(key, _)| key.to_owned())
        .filter(|key| !OWN_KEYS.contains(&key.as_str()) && !settings.contains_key(key))
        .collect();
    for key in dropped {
        table.remove(&key);
    }
    for (key, value) in settings {
        if plugin.settings.get(key) != Some(value) || !table.contains_key(key) {
            table.insert(key, Item::Value(written(value)?));
        }
    }
    Ok(document.to_string())
}

fn parsed(text: &str) -> Result<DocumentMut, String> {
    text.parse()
        .map_err(|error: toml_edit::TomlError| error.message().to_owned())
}

fn renamed(table: &mut Table, old: &str, new: &str) -> Result<bool, String> {
    if !table.contains_key(old) {
        return Ok(false);
    }
    if table.contains_key(new) {
        return Err(format!(
            "it has both {old} and {new} at the root; move what {old} lists into {new}"
        ));
    }
    let keys: Vec<String> = table.iter().map(|(key, _)| key.to_owned()).collect();
    let entries: Vec<(Key, Item)> = keys
        .iter()
        .filter_map(|key| table.remove_entry(key))
        .collect();
    for (key, item) in entries {
        let key = if key.get() == old {
            Key::new(new).with_leaf_decor(key.leaf_decor().clone())
        } else {
            key
        };
        table.insert_formatted(&key, item);
    }
    Ok(true)
}

fn written(value: &Value) -> Result<toml_edit::Value, String> {
    Ok(match value {
        Value::Null => return Err("TOML has no null".to_owned()),
        Value::Bool(flag) => (*flag).into(),
        Value::Number(number) => match number.as_i64() {
            Some(whole) => whole.into(),
            None => number
                .is_f64()
                .then(|| number.as_f64())
                .flatten()
                .ok_or_else(|| format!("{number} is too large for TOML"))?
                .into(),
        },
        Value::String(text) => text.as_str().into(),
        Value::Array(items) => {
            let mut array = Array::new();
            for item in items {
                array.push(written(item)?);
            }
            array.into()
        }
        Value::Object(fields) => {
            let mut table = InlineTable::new();
            for (key, field) in fields {
                table.insert(key, written(field)?);
            }
            table.into()
        }
    })
}
