use std::collections::BTreeMap;

use regex::Regex;
use serde::Deserialize;

use crate::template::is_name;

const PACKAGES: &str = "packages";
pub const YES: &str = "true";
pub const NO: &str = "false";
const SEPARATOR: char = ',';

#[derive(Debug, Clone)]
pub struct Variable {
    pub name: String,
    pub prompt: String,
    pub help: Option<String>,
    pub kind: Kind,
    pub default: Option<String>,
    pub choices: Option<Choices>,
    pub titles: BTreeMap<String, String>,
    pub group: Option<String>,
    pub advanced: bool,
    pub when: Vec<Condition>,
    pub uses: Vec<String>,
    pattern: Option<Pattern>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Choice,
    Choices,
    YesNo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choices {
    Packages,
    Listed(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Condition {
    pub variable: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone)]
struct Pattern {
    shown: String,
    whole: Regex,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct VariableFile {
    prompt: Option<String>,
    help: Option<String>,
    kind: Option<String>,
    pattern: Option<String>,
    choices: Option<toml::Value>,
    default: Option<toml::Value>,
    #[serde(default)]
    titles: BTreeMap<String, String>,
    group: Option<String>,
    #[serde(default)]
    advanced: bool,
    #[serde(default)]
    when: BTreeMap<String, toml::Value>,
    uses: Option<toml::Value>,
}

impl Kind {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Choice => "choice",
            Self::Choices => "choices",
            Self::YesNo => "yes-no",
        }
    }

    fn named(name: &str) -> Option<Self> {
        [Self::Text, Self::Choice, Self::Choices, Self::YesNo]
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}

impl Variable {
    fn plain(name: &str, prompt: &str, kind: Kind) -> Self {
        Self {
            name: name.to_owned(),
            prompt: prompt.to_owned(),
            help: None,
            kind,
            default: None,
            choices: None,
            titles: BTreeMap::new(),
            group: None,
            advanced: false,
            when: Vec::new(),
            uses: Vec::new(),
            pattern: None,
        }
    }

    #[must_use]
    pub fn new(name: &str, prompt: &str, pattern: &str) -> Self {
        Self {
            pattern: Some(Pattern::new(pattern).expect("a built-in pattern is valid")),
            ..Self::plain(name, prompt, Kind::Text)
        }
    }

    #[must_use]
    pub fn package(name: &str, prompt: &str) -> Self {
        Self {
            choices: Some(Choices::Packages),
            ..Self::plain(name, prompt, Kind::Choice)
        }
    }

    #[must_use]
    pub fn listed(name: &str, prompt: &str, choices: Vec<String>) -> Self {
        Self {
            choices: Some(Choices::Listed(choices)),
            ..Self::plain(name, prompt, Kind::Choice)
        }
    }

    #[must_use]
    pub fn defaulting(mut self, value: String) -> Self {
        self.default = Some(value);
        self
    }

    #[must_use]
    pub fn helped(mut self, help: &str) -> Self {
        self.help = Some(help.to_owned());
        self
    }

    pub(crate) fn read(name: String, file: VariableFile) -> Result<Self, String> {
        if !is_name(&name) {
            return Err(format!(
                "variables.{name}: a variable's name has only letters, digits and _, and doesn't start with a digit"
            ));
        }
        let pattern = file
            .pattern
            .as_deref()
            .map(Pattern::new)
            .transpose()
            .map_err(|reason| {
                format!("variables.{name}.pattern isn't a valid pattern: {reason}")
            })?;
        let choices = file
            .choices
            .map(|choices| {
                read_choices(choices).ok_or_else(|| {
                    format!("variables.{name}.choices must be \"packages\" or a list of words")
                })
            })
            .transpose()?;
        let kind = match (file.kind.as_deref(), &choices) {
            (Some(kind), _) => Kind::named(kind).ok_or_else(|| {
                format!(
                    "variables.{name}.kind must be text, choice, choices or yes-no, not {kind:?}"
                )
            })?,
            (None, Some(_)) => Kind::Choice,
            (None, None) => Kind::Text,
        };
        consistent(&name, kind, choices.as_ref(), pattern.as_ref())?;
        if let Some(unknown) = file.titles.keys().find(|title| match &choices {
            Some(Choices::Listed(listed)) => !listed.contains(title),
            _ => true,
        }) {
            return Err(match &choices {
                Some(Choices::Listed(listed)) => format!(
                    "variables.{name}.titles.{unknown} isn't one of its choices, {}",
                    listed.join(", ")
                ),
                _ => format!("variables.{name}.titles needs a list of choices to name"),
            });
        }
        let uses = match file.uses {
            None => Vec::new(),
            Some(_) if choices != Some(Choices::Packages) => {
                return Err(format!(
                    "variables.{name}.uses needs choices = \"packages\""
                ));
            }
            Some(uses) => read_values(uses).ok_or_else(|| {
                format!("variables.{name}.uses must be a package name or a list of them")
            })?,
        };
        let default = file
            .default
            .map(|default| read_default(kind, default))
            .transpose()
            .map_err(|reason| format!("variables.{name}.default {reason}"))?;
        let when = file
            .when
            .into_iter()
            .map(|(variable, values)| {
                read_values(values)
                    .map(|values| Condition {
                        variable: variable.clone(),
                        values,
                    })
                    .ok_or_else(|| {
                        format!(
                            "variables.{name}.when.{variable} must be a word or a list of words"
                        )
                    })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            prompt: file.prompt.unwrap_or_else(|| name.clone()),
            name,
            help: file.help,
            kind,
            default,
            choices,
            titles: file.titles,
            group: file.group,
            advanced: file.advanced,
            when,
            uses,
            pattern,
        })
    }

    #[must_use]
    pub fn title<'a>(&'a self, choice: &'a str) -> &'a str {
        self.titles.get(choice).map_or(choice, String::as_str)
    }

    #[must_use]
    pub fn pattern(&self) -> Option<&str> {
        self.pattern.as_ref().map(|pattern| pattern.shown.as_str())
    }

    #[must_use]
    pub fn offered(&self, packages: &[String]) -> Option<Vec<String>> {
        match &self.choices {
            Some(Choices::Packages) => Some(packages.to_vec()),
            Some(Choices::Listed(listed)) => Some(listed.clone()),
            None => None,
        }
    }

    #[must_use]
    pub fn shown(&self, values: &BTreeMap<String, String>) -> bool {
        self.when.iter().all(|condition| {
            values.get(&condition.variable).is_some_and(|value| {
                let given: Vec<&str> = split(value).collect();
                condition
                    .values
                    .iter()
                    .any(|wanted| given.contains(&wanted.as_str()))
            })
        })
    }

    #[must_use]
    pub fn unset(&self) -> String {
        self.default.clone().unwrap_or_else(|| match self.kind {
            Kind::YesNo => NO.to_owned(),
            Kind::Text | Kind::Choice | Kind::Choices => String::new(),
        })
    }

    pub fn check(&self, value: &str, packages: &[String]) -> Result<(), String> {
        let offered = self.offered(packages).unwrap_or_default();
        let unknown = |choice: &str| {
            if matches!(self.choices, Some(Choices::Packages)) {
                "it must be the name of a package in the workspace".to_owned()
            } else {
                format!("{choice} isn't one of {}", offered.join(", "))
            }
        };
        match self.kind {
            Kind::YesNo if value != YES && value != NO => {
                return Err(format!("it must be {YES} or {NO}"));
            }
            Kind::YesNo => return Ok(()),
            Kind::Choices => {
                let mut seen = Vec::new();
                for choice in split(value) {
                    if !offered.iter().any(|offered| offered == choice) {
                        return Err(unknown(choice));
                    }
                    if seen.contains(&choice) {
                        return Err(format!("{choice} is chosen twice"));
                    }
                    seen.push(choice);
                }
                return Ok(());
            }
            Kind::Text | Kind::Choice if value.is_empty() => {
                return Err("it can't be empty".to_owned());
            }
            Kind::Choice if !offered.iter().any(|choice| choice == value) => {
                return Err(unknown(value));
            }
            Kind::Text | Kind::Choice => {}
        }
        match &self.pattern {
            Some(pattern) if !pattern.whole.is_match(value) => Err(match &self.help {
                Some(help) => format!("it must match {}. {help}", pattern.shown),
                None => format!("it must match {}", pattern.shown),
            }),
            _ => Ok(()),
        }
    }
}

pub fn split(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(SEPARATOR)
        .map(str::trim)
        .filter(|part| !part.is_empty())
}

#[must_use]
pub fn joined(values: &[String]) -> String {
    values.join(&SEPARATOR.to_string())
}

fn read_choices(choices: toml::Value) -> Option<Choices> {
    match choices {
        toml::Value::String(kind) if kind == PACKAGES => Some(Choices::Packages),
        toml::Value::Array(listed) if !listed.is_empty() => {
            read_values(toml::Value::Array(listed)).map(Choices::Listed)
        }
        _ => None,
    }
}

fn read_values(values: toml::Value) -> Option<Vec<String>> {
    match values {
        toml::Value::String(value) => Some(vec![value]),
        toml::Value::Boolean(value) => Some(vec![if value { YES } else { NO }.to_owned()]),
        toml::Value::Array(listed) => listed
            .into_iter()
            .map(|value| match value {
                toml::Value::String(value) => Some(value),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

fn read_default(kind: Kind, default: toml::Value) -> Result<String, String> {
    match (kind, default) {
        (Kind::YesNo, toml::Value::Boolean(value)) => Ok(if value { YES } else { NO }.to_owned()),
        (Kind::YesNo, _) => Err("must be true or false".to_owned()),
        (Kind::Choices, toml::Value::Array(listed)) => read_values(toml::Value::Array(listed))
            .map(|values| joined(&values))
            .ok_or_else(|| "must be a list of words".to_owned()),
        (Kind::Text | Kind::Choice | Kind::Choices, toml::Value::String(value)) => Ok(value),
        (Kind::Choices, _) => Err("must be a list of words".to_owned()),
        (Kind::Text | Kind::Choice, _) => Err("must be text".to_owned()),
    }
}

impl Pattern {
    fn new(shown: &str) -> Result<Self, String> {
        Regex::new(&format!("^(?:{shown})$"))
            .map(|whole| Self {
                shown: shown.to_owned(),
                whole,
            })
            .map_err(|error| error.to_string())
    }
}

fn consistent(
    name: &str,
    kind: Kind,
    choices: Option<&Choices>,
    pattern: Option<&Pattern>,
) -> Result<(), String> {
    match (kind, choices, pattern) {
        (Kind::Choice | Kind::Choices, None, _) => Err(format!(
            "variables.{name} has kind {}, so it needs choices",
            kind.name()
        )),
        (Kind::Text | Kind::YesNo, Some(_), _) => Err(format!(
            "variables.{name} has kind {}, so it can't have choices; use kind choice",
            kind.name()
        )),
        (Kind::YesNo, _, Some(_)) => Err(format!(
            "variables.{name} has kind yes-no, so it can't have a pattern"
        )),
        _ => Ok(()),
    }
}
