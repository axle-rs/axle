use std::collections::BTreeSet;

use serde::{Serialize, Serializer};

const EVERY: &str = "*";
const TYPES: &str = "@types/";

const BUILT_IN: [&str; 42] = [
    "assert",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "domain",
    "events",
    "fs",
    "http",
    "http2",
    "https",
    "inspector",
    "module",
    "net",
    "os",
    "path",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "repl",
    "stream",
    "string_decoder",
    "sys",
    "timers",
    "tls",
    "trace_events",
    "tty",
    "url",
    "util",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub tag: String,
    pub allow: Option<Vec<String>>,
    pub deny: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Import<'a> {
    Relative(&'a str),
    Package(&'a str),
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Via {
    Manifest,
    Implicit,
    Import,
    Plugin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side<'a> {
    pub name: &'a str,
    pub tags: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency<'a> {
    pub from: Side<'a>,
    pub to: Side<'a>,
    pub via: Via,
    pub file: String,
    pub line: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    BoundaryBroken,
    UndeclaredImport,
    ImportCrossesPackage,
    PluginRuleBroken,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    #[default]
    Error,
    Warning,
}

impl Code {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::BoundaryBroken => "boundary-broken",
            Self::UndeclaredImport => "undeclared-import",
            Self::ImportCrossesPackage => "import-crosses-package",
            Self::PluginRuleBroken => "plugin-rule-broken",
        }
    }
}

impl Serialize for Code {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub code: Code,
    pub severity: Severity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    pub project: String,
    pub file: String,
    pub line: Option<usize>,
    pub message: String,
    pub hint: String,
}

#[must_use]
pub fn import(specifier: &str) -> Import<'_> {
    if specifier.starts_with("./")
        || specifier.starts_with("../")
        || specifier == "."
        || specifier == ".."
    {
        return Import::Relative(specifier);
    }
    match package_name(specifier) {
        Some(name) if !BUILT_IN.contains(&name) => Import::Package(name),
        _ => Import::Other,
    }
}

#[must_use]
pub fn package_name(specifier: &str) -> Option<&str> {
    if specifier.contains(':') || specifier.starts_with(['#', '/', '.', '~', '_']) {
        return None;
    }
    let mut segments = specifier.splitn(3, '/');
    let first = segments.next()?;
    let name = if let Some(scope) = first.strip_prefix('@') {
        let second = segments.next()?;
        if scope.is_empty() || second.is_empty() {
            return None;
        }
        &specifier[..first.len() + 1 + second.len()]
    } else {
        first
    };
    let valid = !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "@/-._~".contains(character));
    valid.then_some(name)
}

#[must_use]
pub fn declares(declared: &BTreeSet<String>, name: &str) -> bool {
    declared.contains(name) || declared.contains(&types(name))
}

fn types(name: &str) -> String {
    let bare = name
        .strip_prefix('@')
        .map_or_else(|| name.to_owned(), |scoped| scoped.replacen('/', "__", 1));
    format!("{TYPES}{bare}")
}

fn matches(tag: &str, tags: &[String]) -> bool {
    tag == EVERY || tags.iter().any(|own| own == tag)
}

fn either(tags: &[String]) -> String {
    match tags {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

fn opening(dependency: &Dependency<'_>) -> String {
    let Dependency { from, to, via, .. } = dependency;
    let place = dependency.line.map_or_else(
        || dependency.file.clone(),
        |line| format!("{}:{line}", dependency.file),
    );
    match via {
        Via::Manifest => format!("{place} makes {} depend on {}", from.name, to.name),
        Via::Implicit => format!(
            "{place} gives {} an implicit dependency on {}",
            from.name, to.name
        ),
        Via::Import => format!("{place} imports {}", to.name),
        Via::Plugin => format!("a plugin makes {} depend on {}", from.name, to.name),
    }
}

#[must_use]
pub fn broken(rules: &[Rule], dependency: &Dependency<'_>) -> Vec<Problem> {
    let mut problems = Vec::new();
    for rule in rules
        .iter()
        .filter(|rule| matches(&rule.tag, dependency.from.tags))
    {
        let refusing = |what: &str| {
            if rule.tag == EVERY {
                format!("no project may depend on {what}")
            } else {
                format!("projects tagged {} may not depend on {what}", rule.tag)
            }
        };
        let removal = format!(
            "Remove the dependency of {} on {}, or change the rule in axle.toml.",
            dependency.from.name, dependency.to.name
        );
        if let Some(allow) = &rule.allow
            && !allow.iter().any(|tag| matches(tag, dependency.to.tags))
        {
            let (broken, hint) = if allow.is_empty() {
                (refusing("another project"), removal.clone())
            } else {
                let about = if rule.tag == EVERY {
                    "every project".to_owned()
                } else {
                    format!("projects tagged {}", rule.tag)
                };
                (
                    format!("{about} may only depend on {}", either(allow)),
                    format!(
                        "Move what {} needs from {} into a project tagged {}, or change the rule in axle.toml.",
                        dependency.from.name,
                        dependency.to.name,
                        either(allow)
                    ),
                )
            };
            problems.push(problem(dependency, &broken, hint));
        }
        let denied: Vec<String> = rule
            .deny
            .iter()
            .filter(|tag| matches(tag, dependency.to.tags))
            .cloned()
            .collect();
        if !denied.is_empty() {
            problems.push(problem(dependency, &refusing(&either(&denied)), removal));
        }
    }
    problems
}

fn problem(dependency: &Dependency<'_>, rule: &str, hint: String) -> Problem {
    Problem {
        code: Code::BoundaryBroken,
        severity: Severity::Error,
        plugin: None,
        rule: None,
        project: dependency.from.name.to_owned(),
        file: dependency.file.clone(),
        line: dependency.line,
        message: format!("{}, but {rule}", opening(dependency)),
        hint,
    }
}

#[must_use]
pub fn undeclared(
    project: &str,
    file: &str,
    line: Option<usize>,
    name: &str,
    manifest: &str,
    install: &str,
) -> Problem {
    let place = line.map_or_else(|| file.to_owned(), |line| format!("{file}:{line}"));
    Problem {
        code: Code::UndeclaredImport,
        severity: Severity::Error,
        plugin: None,
        rule: None,
        project: project.to_owned(),
        file: file.to_owned(),
        line,
        message: format!("{place} imports {name}, which {manifest} doesn't declare"),
        hint: format!(
            "Add {name} to the dependencies in {manifest}, for example with {install}, so it doesn't rely on another package's."
        ),
    }
}

#[must_use]
pub fn crossing(
    project: &str,
    file: &str,
    line: Option<usize>,
    specifier: &str,
    other: &str,
    packages: bool,
) -> Problem {
    let place = line.map_or_else(|| file.to_owned(), |line| format!("{file}:{line}"));
    let hint = if packages {
        format!(
            "Import it by the package's name, {other}, and declare it as a dependency, so its package.json and exports apply."
        )
    } else {
        format!(
            "Move what {project} needs from {other} into a package both can depend on, and import it by that package's name."
        )
    };
    Problem {
        code: Code::ImportCrossesPackage,
        severity: Severity::Error,
        plugin: None,
        rule: None,
        project: project.to_owned(),
        file: file.to_owned(),
        line,
        message: format!("{place} imports {specifier}, which is inside {other}"),
        hint,
    }
}

#[must_use]
pub fn ignored(patterns: &[String], specifier: &str) -> bool {
    patterns.iter().any(|pattern| wildcard(pattern, specifier))
}

fn wildcard(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        match rest.find(part) {
            Some(start) => rest = &rest[start + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}
