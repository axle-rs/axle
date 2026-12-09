use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use axle_paths::RelativePath;
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use ignore::{DirEntry, WalkBuilder, WalkState};

#[derive(Debug)]
pub struct Search<'a> {
    pub patterns: &'a [String],
    pub marker: &'a str,
}

#[derive(Debug)]
pub struct Found<T> {
    pub folders: Vec<(RelativePath, T)>,
    pub unmatched: Vec<String>,
    pub unreadable: Vec<Unreadable>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Unreadable {
    pub folder: String,
    pub reason: String,
}

#[derive(Debug)]
pub enum Error {
    InvalidPattern { pattern: String, reason: String },
    TooComplex { reason: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPattern { pattern, reason } => {
                write!(f, "the pattern \"{pattern}\" isn't valid: {reason}")
            }
            Self::TooComplex { reason } => {
                write!(
                    f,
                    "the patterns are too complex to match together: {reason}"
                )
            }
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, Default)]
pub struct Matcher {
    include: GlobSet,
    exclude: GlobSet,
}

impl Matcher {
    pub fn new<'a>(patterns: impl IntoIterator<Item = &'a str>) -> Result<Self, Error> {
        Self::from_pairs(
            patterns
                .into_iter()
                .map(|pattern| match pattern.strip_prefix('!') {
                    Some(excluded) => (excluded, true),
                    None => (pattern, false),
                }),
        )
    }

    pub fn from_pairs<'a>(
        patterns: impl IntoIterator<Item = (&'a str, bool)>,
    ) -> Result<Self, Error> {
        let mut include = GlobSetBuilder::new();
        let mut exclude = GlobSetBuilder::new();
        for (pattern, excluded) in patterns {
            let glob = GlobBuilder::new(trim(pattern))
                .literal_separator(true)
                .build()
                .map_err(|error| Error::InvalidPattern {
                    pattern: pattern.to_owned(),
                    reason: error.kind().to_string(),
                })?;
            if excluded { &mut exclude } else { &mut include }.add(glob);
        }
        let build = |set: GlobSetBuilder| {
            set.build().map_err(|error| Error::TooComplex {
                reason: error.to_string(),
            })
        };
        Ok(Self {
            include: build(include)?,
            exclude: build(exclude)?,
        })
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.include.is_empty()
    }

    #[must_use]
    pub fn matches(&self, path: &str) -> bool {
        self.include.is_match(path) && !self.exclude.is_match(path)
    }

    fn hits(&self, path: &str) -> Vec<usize> {
        if self.exclude.is_match(path) {
            Vec::new()
        } else {
            self.include.matches(path)
        }
    }
}

#[must_use]
pub fn is_glob(text: &str) -> bool {
    text.contains(['*', '?', '[', '{'])
}

struct Patterns<'a> {
    includes: Vec<&'a str>,
    matcher: Matcher,
    reach: Vec<Reach>,
}

struct Reach {
    prefix: Vec<String>,
    depth: Option<usize>,
}

impl Reach {
    fn new(pattern: &str) -> Self {
        let parts: Vec<&str> = pattern.split('/').collect();
        let prefix = parts
            .iter()
            .take_while(|part| !is_glob(part))
            .map(|&part| part.to_owned())
            .collect();
        let depth = (!parts.iter().any(|part| part.contains("**"))).then_some(parts.len());
        Self { prefix, depth }
    }

    fn may_contain(&self, folder: &[&str]) -> bool {
        let shared = folder.len().min(self.prefix.len());
        folder[..shared] == self.prefix[..shared]
            && self.depth.is_none_or(|depth| folder.len() <= depth)
    }
}

impl<'a> Patterns<'a> {
    fn new(patterns: &'a [String]) -> Result<Self, Error> {
        let includes: Vec<&str> = patterns
            .iter()
            .map(String::as_str)
            .filter(|pattern| !pattern.starts_with('!'))
            .collect();
        Ok(Self {
            reach: includes
                .iter()
                .map(|pattern| Reach::new(trim(pattern)))
                .collect(),
            includes,
            matcher: Matcher::new(patterns.iter().map(String::as_str))?,
        })
    }

    fn may_contain(&self, folder: &RelativePath) -> bool {
        let parts: Vec<&str> = folder.as_str().split('/').collect();
        self.reach.iter().any(|reach| reach.may_contain(&parts))
    }
}

fn trim(raw: &str) -> &str {
    raw.trim_start_matches("./").trim_end_matches('/')
}

struct Visit<T> {
    path: RelativePath,
    hits: Vec<usize>,
    value: T,
}

fn unreadable(root: &Path, error: &ignore::Error) -> Unreadable {
    let mut inner = error;
    let mut folder = None;
    loop {
        match inner {
            ignore::Error::WithPath { path, err } => {
                folder = Some(path.clone());
                inner = err;
            }
            ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
                inner = err;
            }
            _ => break,
        }
    }
    Unreadable {
        folder: folder.map_or_else(
            || ".".to_owned(),
            |path: PathBuf| RelativePath::new(path.strip_prefix(root).unwrap_or(&path)).to_string(),
        ),
        reason: inner.to_string(),
    }
}

struct Walk<'a, T, F> {
    root: &'a Path,
    marker: &'a str,
    patterns: &'a Patterns<'a>,
    read: &'a F,
    visits: Mutex<Vec<Visit<T>>>,
    unreadable: Mutex<Vec<Unreadable>>,
}

impl<T, F> Walk<'_, T, F>
where
    F: Fn(&Path, &RelativePath) -> T,
{
    fn skip_unreadable(&self, folder: Unreadable) -> WalkState {
        self.unreadable
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(folder);
        WalkState::Skip
    }

    fn visit(&self, entry: &DirEntry) -> WalkState {
        if entry.depth() == 0 || !entry.file_type().is_some_and(|kind| kind.is_dir()) {
            return WalkState::Continue;
        }
        let relative = entry
            .path()
            .strip_prefix(self.root)
            .unwrap_or_else(|_| entry.path());
        let path = RelativePath::new(relative);
        if !self.patterns.may_contain(&path) {
            return WalkState::Skip;
        }
        if relative.to_str().is_none() {
            return self.skip_unreadable(Unreadable {
                folder: path.to_string(),
                reason: "its name isn't valid Unicode".to_owned(),
            });
        }
        let hits = self.patterns.matcher.hits(path.as_str());
        let marker = entry.path().join(self.marker);
        if !hits.is_empty() && marker.is_file() {
            let value = (self.read)(&marker, &path);
            self.visits
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(Visit { path, hits, value });
        }
        WalkState::Continue
    }

    fn found(self) -> Found<T> {
        let mut visits = self
            .visits
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        visits.sort_by(|left, right| left.path.cmp(&right.path));
        let mut unreadable = self
            .unreadable
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        unreadable.sort_by(|left, right| left.folder.cmp(&right.folder));
        let mut matched = vec![false; self.patterns.includes.len()];
        for hit in visits.iter().flat_map(|visit| &visit.hits) {
            matched[*hit] = true;
        }
        Found {
            folders: visits
                .into_iter()
                .map(|visit| (visit.path, visit.value))
                .collect(),
            unmatched: self
                .patterns
                .includes
                .iter()
                .zip(&matched)
                .filter(|(_, hit)| !**hit)
                .map(|(pattern, _)| (*pattern).to_owned())
                .collect(),
            unreadable,
        }
    }
}

fn walker(start: &Path) -> WalkBuilder {
    let mut builder = WalkBuilder::new(start);
    builder
        .hidden(false)
        .require_git(false)
        .filter_entry(|entry| !axle_paths::skipped(entry.file_name()));
    builder
}

pub fn walk<T, F>(root: &Path, search: &Search<'_>, read: F) -> Result<Found<T>, Error>
where
    T: Send,
    F: Fn(&Path, &RelativePath) -> T + Sync,
{
    let patterns = Patterns::new(search.patterns)?;
    let walk = Walk {
        root,
        marker: search.marker,
        patterns: &patterns,
        read: &read,
        visits: Mutex::new(Vec::new()),
        unreadable: Mutex::new(Vec::new()),
    };
    walker(root).build_parallel().run(|| {
        let walk = &walk;
        Box::new(move |entry| match entry {
            Ok(entry) => walk.visit(&entry),
            Err(error) => {
                walk.skip_unreadable(unreadable(root, &error));
                WalkState::Continue
            }
        })
    });
    Ok(walk.found())
}

#[must_use]
pub fn files(root: &Path, folder: &RelativePath, matcher: &Matcher) -> Vec<(RelativePath, u64)> {
    let start = root.join(axle_paths::prefix(folder.as_str()));
    let mut found: Vec<(RelativePath, u64)> = walker(&start)
        .build()
        .flatten()
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .filter_map(|entry| {
            let inside = RelativePath::new(entry.path().strip_prefix(&start).ok()?);
            matcher.matches(inside.as_str()).then(|| {
                let size = entry.metadata().map_or(0, |metadata| metadata.len());
                let from_root = entry
                    .path()
                    .strip_prefix(root)
                    .unwrap_or_else(|_| entry.path());
                (RelativePath::new(from_root), size)
            })
        })
        .collect();
    found.sort();
    found
}
