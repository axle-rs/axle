mod bun;
mod npm;
mod pnpm;
mod yarn;

use std::collections::BTreeSet;
use std::fmt;

#[derive(Debug, Clone, Copy)]
pub struct Importer<'a> {
    pub path: &'a str,
    pub ranges: &'a [(String, String)],
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Lockfile {
    pub uses: Vec<BTreeSet<String>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Binary,
    Unknown(String),
    Version(String),
    Parse(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Binary => f.write_str("Axle doesn't read Bun's older binary lockfile"),
            Self::Unknown(file) => write!(f, "Axle doesn't read {file}"),
            Self::Version(version) => write!(f, "Axle doesn't read lockfile version {version}"),
            Self::Parse(reason) => write!(f, "it doesn't parse: {reason}"),
        }
    }
}

impl std::error::Error for Error {}

pub fn read(file: &str, text: &str, importers: &[Importer<'_>]) -> Result<Lockfile, Error> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let uses = match file {
        "pnpm-lock.yaml" | "aube-lock.yaml" | "nub.lock" => {
            pnpm::read(last_document(text).1, importers)
        }
        "package-lock.json" => npm::read(text, importers),
        "yarn.lock" => yarn::read(text, importers),
        "bun.lock" => bun::read(text, importers),
        "bun.lockb" => Err(Error::Binary),
        other => Err(Error::Unknown(other.to_owned())),
    }?;
    Ok(Lockfile { uses })
}

pub(crate) struct Closure<K> {
    seen: BTreeSet<K>,
    found: BTreeSet<String>,
    stack: Vec<K>,
}

impl<K: Ord + Clone> Closure<K> {
    pub(crate) const fn new() -> Self {
        Self {
            seen: BTreeSet::new(),
            found: BTreeSet::new(),
            stack: Vec::new(),
        }
    }

    pub(crate) fn visit(&mut self, key: K, identity: &str) {
        if self.seen.insert(key.clone()) {
            self.found.insert(identity.to_owned());
            self.stack.push(key);
        }
    }

    pub(crate) fn next(&mut self) -> Option<K> {
        self.stack.pop()
    }

    pub(crate) fn finish(self) -> BTreeSet<String> {
        self.found
    }
}

pub(crate) fn parse_error(error: &impl fmt::Display) -> Error {
    Error::Parse(error.to_string())
}

pub(crate) fn pinned<'a>(version: &'a str, resolved: Option<&'a str>, checked: bool) -> &'a str {
    match resolved {
        Some(resolved) if !checked => resolved,
        _ => version,
    }
}

#[must_use]
pub fn last_document(text: &str) -> (&str, &str) {
    let mut start = 0;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        offset += line.len();
        if line.trim_end() == "---" {
            start = offset;
        }
    }
    text.split_at(start)
}

#[must_use]
pub fn nested(key: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut parts = key.split('/');
    let mut offset = 0;
    while let Some(part) = parts.next() {
        let mut end = offset + part.len();
        if part.starts_with('@')
            && let Some(name) = parts.next()
        {
            end += 1 + name.len();
        }
        names.push(&key[offset..end]);
        offset = end + 1;
    }
    names
}

#[must_use]
pub fn descriptor_name(descriptor: &str) -> &str {
    let start = usize::from(descriptor.starts_with('@'));
    descriptor[start..]
        .find('@')
        .map_or(descriptor, |end| &descriptor[..start + end])
}

#[must_use]
pub fn yarn_classic(text: &str) -> bool {
    text.contains("# yarn lockfile v1")
}
