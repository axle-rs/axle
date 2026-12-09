use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) table: bool,
}

#[derive(Debug)]
pub(crate) struct Schema(Value);

#[derive(Debug, Clone, Copy)]
struct Node<'a> {
    outer: &'a Value,
    inner: &'a Value,
}

impl Schema {
    pub(crate) const fn new(schema: Value) -> Self {
        Self(schema)
    }

    fn resolve<'a>(&'a self, mut value: &'a Value) -> &'a Value {
        for _ in 0..8 {
            let reference = value.get("$ref").and_then(Value::as_str).or_else(|| {
                match value
                    .get("allOf")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                {
                    Some([only]) => only.get("$ref").and_then(Value::as_str),
                    _ => None,
                }
            });
            let Some(name) = reference.and_then(|path| path.strip_prefix("#/definitions/")) else {
                break;
            };
            match self.0.get("definitions").and_then(|found| found.get(name)) {
                Some(found) => value = found,
                None => break,
            }
        }
        value
    }

    fn node(&self, path: &[String]) -> Option<Node<'_>> {
        let mut node = Node {
            outer: &self.0,
            inner: &self.0,
        };
        for key in path {
            let next = node
                .inner
                .get("properties")
                .and_then(|properties| properties.get(key))
                .or_else(|| {
                    node.inner
                        .get("additionalProperties")
                        .filter(|found| found.is_object())
                })?;
            node = Node {
                outer: next,
                inner: self.resolve(next),
            };
        }
        Some(node)
    }

    pub(crate) fn keys(&self, path: &[String]) -> Vec<Key> {
        let Some(properties) = self
            .node(path)
            .and_then(|node| node.inner.get("properties"))
            .and_then(Value::as_object)
        else {
            return Vec::new();
        };
        properties
            .iter()
            .map(|(name, value)| {
                let inner = self.resolve(value);
                Key {
                    name: name.clone(),
                    description: description(value, inner),
                    table: inner.get("type").and_then(Value::as_str) == Some("object"),
                }
            })
            .collect()
    }

    pub(crate) fn description(&self, path: &[String]) -> Option<String> {
        let node = self.node(path)?;
        Some(description(node.outer, node.inner)).filter(|found| !found.is_empty())
    }

    pub(crate) fn values(&self, path: &[String]) -> Vec<String> {
        let Some(node) = self.node(path) else {
            return Vec::new();
        };
        let inner = node
            .inner
            .get("items")
            .map_or(node.inner, |items| self.resolve(items));
        if let Some(choices) = inner.get("enum").and_then(Value::as_array) {
            return choices
                .iter()
                .filter_map(|choice| choice.as_str().map(|text| format!("\"{text}\"")))
                .collect();
        }
        if inner.get("type").and_then(Value::as_str) == Some("boolean") {
            return vec!["true".to_owned(), "false".to_owned()];
        }
        Vec::new()
    }
}

fn description(outer: &Value, inner: &Value) -> String {
    outer
        .get("description")
        .or_else(|| inner.get("description"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use axle_config::FileKind;

    use super::*;

    fn path(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|key| (*key).to_owned()).collect()
    }

    #[test]
    fn walks_tables_maps_and_references() {
        let schema = Schema::new(axle_config::file_schema(FileKind::Root));
        let names = |keys: &[&str]| -> Vec<String> {
            schema
                .keys(&path(keys))
                .into_iter()
                .map(|key| key.name)
                .collect()
        };
        assert!(names(&[]).contains(&"extends".to_owned()));
        assert!(names(&["tasks", "build"]).contains(&"dependsOn".to_owned()));
        assert!(!names(&["tasks", "build", "variants", "ci"]).contains(&"variants".to_owned()));
        assert!(names(&["run"]).contains(&"continue".to_owned()));
        assert!(
            schema
                .keys(&[])
                .iter()
                .any(|key| key.name == "run" && key.table)
        );
        assert!(
            schema
                .description(&path(&["tasks", "build", "dependsOn"]))
                .is_some_and(|text| text.contains("^build"))
        );
        assert_eq!(schema.description(&path(&["nothing"])), None);
    }

    #[test]
    fn lists_the_values_a_key_takes() {
        let schema = Schema::new(axle_config::file_schema(FileKind::Root));
        assert_eq!(
            schema.values(&path(&["run", "continue"])),
            ["\"never\"", "\"always\"", "\"dependencies-successful\""]
        );
        assert_eq!(
            schema.values(&path(&["tasks", "build", "cache"])),
            ["true", "false"]
        );
        assert_eq!(
            schema.values(&path(&["tasks", "build", "command"])),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_project_file_has_only_its_own_keys() {
        let schema = Schema::new(axle_config::file_schema(FileKind::Package));
        let names: Vec<String> = schema.keys(&[]).into_iter().map(|key| key.name).collect();
        assert!(names.contains(&"tags".to_owned()));
        assert!(!names.contains(&"extends".to_owned()));
    }
}
