use std::collections::BTreeMap;

use crate::Project;

const OPEN: &str = "{{";
const CLOSE: &str = "}}";
const FILTERS: [&str; 7] = [
    "kebab", "camel", "pascal", "snake", "upper", "lower", "folder",
];
const FOLDER: &str = "folder";

enum Expression<'a> {
    Variable(&'a str),
    Text(&'a str),
    Filtered(&'a str, Box<Self>),
}

pub fn render(
    text: &str,
    values: &BTreeMap<String, String>,
    projects: &[Project],
) -> Result<String, String> {
    let mut rendered = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(OPEN) {
        rendered.push_str(&rest[..start]);
        let after = &rest[start + OPEN.len()..];
        let found = after
            .find(CLOSE)
            .and_then(|end| expression(&after[..end]).map(|expression| (end, expression)));
        let Some((end, expression)) = found else {
            rendered.push_str(OPEN);
            rest = after;
            continue;
        };
        let value = evaluated(&expression, values, projects).map_err(|reason| {
            let line = text[..text.len() - rest.len() + start]
                .matches('\n')
                .count()
                + 1;
            format!("line {line}: {reason}")
        })?;
        rendered.push_str(&value);
        rest = &after[end + CLOSE.len()..];
    }
    rendered.push_str(rest);
    Ok(rendered)
}

pub(crate) fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|next| next.is_ascii_alphanumeric() || next == '_')
}

fn expression(text: &str) -> Option<Expression<'_>> {
    let text = text.trim();
    if let Some(inside) = text
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .filter(|inside| !inside.contains('"'))
    {
        return Some(Expression::Text(inside));
    }
    if is_name(text) {
        return Some(Expression::Variable(text));
    }
    let (filter, argument) = text.strip_suffix(')')?.split_once('(')?;
    let filter = filter.trim();
    is_name(filter).then_some(())?;
    Some(Expression::Filtered(
        filter,
        Box::new(expression(argument)?),
    ))
}

fn evaluated(
    expression: &Expression<'_>,
    values: &BTreeMap<String, String>,
    projects: &[Project],
) -> Result<String, String> {
    match expression {
        Expression::Text(text) => Ok((*text).to_owned()),
        Expression::Variable(name) => values
            .get(*name)
            .cloned()
            .ok_or_else(|| format!("the generator has no variable named {name}")),
        Expression::Filtered(filter, argument) => {
            let value = evaluated(argument, values, projects)?;
            if *filter == FOLDER {
                return projects
                    .iter()
                    .find(|project| project.name == value)
                    .map(|project| project.path.clone())
                    .ok_or_else(|| format!("there's no package named {value} for folder"));
            }
            filtered(filter, &value).ok_or_else(|| {
                format!(
                    "there's no filter named {filter}; the filters are {}",
                    FILTERS.join(", ")
                )
            })
        }
    }
}

fn filtered(filter: &str, value: &str) -> Option<String> {
    let words = words(value);
    Some(match filter {
        "kebab" => lowered(&words).join("-"),
        "snake" => lowered(&words).join("_"),
        "pascal" => words.iter().map(|word| capitalized(word)).collect(),
        "camel" => words
            .iter()
            .enumerate()
            .map(|(index, word)| {
                if index == 0 {
                    word.to_lowercase()
                } else {
                    capitalized(word)
                }
            })
            .collect(),
        "upper" => value.to_uppercase(),
        "lower" => value.to_lowercase(),
        _ => return None,
    })
}

fn words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut words = Vec::new();
    let mut word = String::new();
    for (index, &char) in chars.iter().enumerate() {
        if !char.is_alphanumeric() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            continue;
        }
        let next_is_lower = chars.get(index + 1).is_some_and(|next| next.is_lowercase());
        let starts = char.is_uppercase()
            && index
                .checked_sub(1)
                .and_then(|previous| chars.get(previous))
                .is_some_and(|previous| {
                    previous.is_lowercase()
                        || previous.is_numeric()
                        || (previous.is_uppercase() && next_is_lower)
                });
        if starts && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        word.push(char);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn lowered(words: &[String]) -> Vec<String> {
    words.iter().map(|word| word.to_lowercase()).collect()
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first
            .to_uppercase()
            .chain(chars.flat_map(char::to_lowercase))
            .collect()
    })
}
