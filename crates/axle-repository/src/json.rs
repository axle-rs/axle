use jsonc_parser::ast;
use jsonc_parser::common::Ranged;
use jsonc_parser::cst::CstRootNode;
use jsonc_parser::errors::ParseError;
use jsonc_parser::{CollectOptions, ParseOptions, json, parse_to_ast};

use crate::Error;
use crate::manifest::FILE_SHAPE;

#[derive(Debug, Clone, PartialEq)]
pub struct Json {
    pub value: Value,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Self> {
        self.entries()
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    #[must_use]
    pub fn entries(&self) -> &[(String, Self)] {
        match &self.value {
            Value::Object(entries) => entries,
            _ => &[],
        }
    }

    #[must_use]
    pub fn items(&self) -> &[Self] {
        match &self.value {
            Value::Array(items) => items,
            _ => &[],
        }
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match &self.value {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_bool(&self) -> Option<bool> {
        match self.value {
            Value::Bool(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn strings(&self) -> Option<Vec<String>> {
        match &self.value {
            Value::Array(items) => items
                .iter()
                .map(|item| item.as_str().map(ToOwned::to_owned))
                .collect(),
            _ => None,
        }
    }
}

pub fn parse(text: &str, file: &str) -> Result<Json, Error> {
    let parsed = parse_to_ast(text, &CollectOptions::default(), &ParseOptions::default())
        .map_err(|error| mistake(file, &error))?;
    let lines = Lines::new(text);
    Ok(parsed.value.map_or(
        Json {
            value: Value::Null,
            line: 1,
        },
        |value| lines.convert(value),
    ))
}

pub fn with_entry(
    text: &str,
    file: &str,
    object: &str,
    name: &str,
    value: &str,
) -> Result<String, Error> {
    let root = CstRootNode::parse(text, &ParseOptions::default())
        .map_err(|error| mistake(file, &error))?;
    let top = root.object_value().ok_or_else(|| Error::Parse {
        file: file.to_owned(),
        line: 1,
        column: 1,
        reason: FILE_SHAPE.to_owned(),
    })?;
    let entries = top.object_value_or_set(object);
    let place = entries
        .properties()
        .iter()
        .take_while(|property| {
            property
                .decoded_name()
                .is_some_and(|found| found.as_str() < name)
        })
        .count();
    entries.insert(place, name, json!(value));
    Ok(root.to_string())
}

struct Lines(Vec<usize>);

impl Lines {
    fn new(text: &str) -> Self {
        Self(
            text.match_indices('\n')
                .map(|(position, _)| position)
                .collect(),
        )
    }

    fn line(&self, offset: usize) -> usize {
        self.0.partition_point(|&end| end < offset) + 1
    }

    fn convert(&self, value: ast::Value<'_>) -> Json {
        let line = self.line(value.start());
        let value = match value {
            ast::Value::NullKeyword(_) => Value::Null,
            ast::Value::BooleanLit(found) => Value::Bool(found.value),
            ast::Value::NumberLit(found) => Value::Number(found.value.to_owned()),
            ast::Value::StringLit(found) => Value::String(found.value.into_owned()),
            ast::Value::Array(found) => Value::Array(
                found
                    .elements
                    .into_iter()
                    .map(|item| self.convert(item))
                    .collect(),
            ),
            ast::Value::Object(found) => Value::Object(
                found
                    .properties
                    .into_iter()
                    .map(|property| {
                        let line = self.line(property.range.start);
                        let mut converted = self.convert(property.value);
                        converted.line = line;
                        (property.name.into_string(), converted)
                    })
                    .collect(),
            ),
        };
        Json { value, line }
    }
}

fn mistake(file: &str, error: &ParseError) -> Error {
    Error::Parse {
        file: file.to_owned(),
        line: error.line_display(),
        column: error.column_display(),
        reason: error.kind().to_string(),
    }
}
