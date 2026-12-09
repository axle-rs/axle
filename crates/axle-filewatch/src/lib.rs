use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use axle_globwalk::Matcher;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{Match, WalkBuilder};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};

const QUIET: Duration = Duration::from_millis(100);
const LONGEST: Duration = Duration::from_secs(1);
const GITIGNORE: &str = ".gitignore";
const EXCLUDE: &str = ".git/info/exclude";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Changes {
    pub files: Vec<String>,
}

#[derive(Debug)]
pub enum Error {
    Ignore(axle_globwalk::Error),
    Watch(notify::Error),
}

impl Error {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Ignore(_) => "file-has-a-mistake",
            Self::Watch(_) => "could-not-watch",
        }
    }

    #[must_use]
    pub fn hint(&self) -> String {
        match self {
            Self::Ignore(_) => "Fix the pattern under [watch] in axle.toml, then run axle again.",
            Self::Watch(_) => {
                "Check that the repository's folder still exists. On Linux, raise fs.inotify.max_user_watches if the system ran out of watches."
            }
        }
        .to_owned()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ignore(error) => write!(f, "axle.toml has a mistake under [watch]: {error}"),
            Self::Watch(error) => write!(f, "Axle couldn't watch the repository's files: {error}"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug)]
pub struct Watcher {
    _watcher: RecommendedWatcher,
}

#[derive(Debug)]
struct Ignores {
    root: PathBuf,
    globs: Matcher,
    gitignores: Vec<(PathBuf, Gitignore)>,
}

impl Ignores {
    fn new(root: &Path, globs: Matcher) -> Self {
        let mut ignores = Self {
            root: root.to_path_buf(),
            globs,
            gitignores: Vec::new(),
        };
        ignores.read();
        ignores
    }

    fn read(&mut self) {
        let mut found: Vec<(PathBuf, Gitignore)> = WalkBuilder::new(&self.root)
            .hidden(false)
            .require_git(false)
            .filter_entry(|entry| !axle_paths::skipped(entry.file_name()))
            .build()
            .flatten()
            .filter(|entry| entry.file_name() == GITIGNORE)
            .filter_map(|entry| {
                let folder = entry.path().parent()?.to_path_buf();
                let mut builder = GitignoreBuilder::new(&folder);
                builder.add(entry.path());
                Some((folder, builder.build().ok()?))
            })
            .collect();
        let mut exclude = GitignoreBuilder::new(&self.root);
        exclude.add(self.root.join(EXCLUDE));
        if let Ok(exclude) = exclude.build() {
            found.push((self.root.clone(), exclude));
        }
        found.sort_by_key(|(folder, _)| std::cmp::Reverse(folder.components().count()));
        self.gitignores = found;
    }

    fn everything(&self) -> Vec<String> {
        WalkBuilder::new(&self.root)
            .standard_filters(false)
            .filter_entry(|entry| !axle_paths::skipped(entry.file_name()))
            .build()
            .flatten()
            .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
            .filter_map(|entry| {
                let inside = entry.path().strip_prefix(&self.root).ok()?;
                let name = axle_paths::RelativePath::new(inside).to_string();
                (!self.ignored(entry.path(), &name)).then_some(name)
            })
            .collect()
    }

    fn ignored(&self, path: &Path, relative: &str) -> bool {
        if relative
            .split('/')
            .any(|part| axle_paths::skipped(part.as_ref()))
            || self.globs.matches(relative)
        {
            return true;
        }
        let folder = path.is_dir();
        for (root, gitignore) in &self.gitignores {
            if path.starts_with(root) {
                match gitignore.matched_path_or_any_parents(path, folder) {
                    Match::Ignore(_) => return true,
                    Match::Whitelist(_) => return false,
                    Match::None => {}
                }
            }
        }
        false
    }
}

fn roots(root: &Path) -> Vec<PathBuf> {
    let mut roots = vec![root.to_path_buf()];
    if let Ok(real) = root.canonicalize() {
        let text = real.to_string_lossy();
        let real = text
            .strip_prefix(r"\\?\")
            .map_or_else(|| real.clone(), PathBuf::from);
        if real != root {
            roots.push(real);
        }
    }
    roots
}

fn relative(roots: &[PathBuf], path: &Path) -> Option<String> {
    let inside = roots.iter().find_map(|root| path.strip_prefix(root).ok())?;
    let name = axle_paths::RelativePath::new(inside).to_string();
    (!name.is_empty()).then_some(name)
}

enum Raw {
    Paths(Vec<PathBuf>),
    Rescan,
}

pub fn watch(root: &Path, ignore: &[String]) -> Result<(Watcher, Receiver<Changes>), Error> {
    let globs = Matcher::new(ignore.iter().map(String::as_str)).map_err(Error::Ignore)?;
    let (raw, events) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else {
            let _ = raw.send(Raw::Rescan);
            return;
        };
        if event.need_rescan() {
            let _ = raw.send(Raw::Rescan);
        } else if !matches!(event.kind, EventKind::Access(_)) {
            let _ = raw.send(Raw::Paths(event.paths));
        }
    })
    .map_err(Error::Watch)?;
    watcher
        .watch(root, RecursiveMode::Recursive)
        .map_err(Error::Watch)?;
    let (changes, received) = mpsc::channel();
    let ignores = Ignores::new(root, globs);
    let roots = roots(root);
    thread::spawn(move || collect(&roots, ignores, &events, &changes));
    Ok((Watcher { _watcher: watcher }, received))
}

fn collect(
    roots: &[PathBuf],
    mut ignores: Ignores,
    events: &Receiver<Raw>,
    changes: &Sender<Changes>,
) {
    let mut files = BTreeSet::new();
    let mut first: Option<Instant> = None;
    loop {
        let received = match first {
            None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(first) => {
                let left = LONGEST.saturating_sub(first.elapsed());
                if left.is_zero() {
                    Err(RecvTimeoutError::Timeout)
                } else {
                    events.recv_timeout(QUIET.min(left))
                }
            }
        };
        match received {
            Ok(Raw::Rescan) => {
                ignores.read();
                files.extend(ignores.everything());
                first.get_or_insert_with(Instant::now);
            }
            Ok(Raw::Paths(paths)) => {
                if paths.iter().any(|path| {
                    path.file_name() == Some(GITIGNORE.as_ref()) || path.ends_with(EXCLUDE)
                }) {
                    ignores.read();
                }
                let before = files.len();
                files.extend(paths.iter().filter_map(|path| {
                    let name = relative(roots, path)?;
                    let path = ignores.root.join(&name);
                    (!path.is_dir() && !ignores.ignored(&path, &name)).then_some(name)
                }));
                if files.len() > before {
                    first.get_or_insert_with(Instant::now);
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                first = None;
                let batch = Changes {
                    files: std::mem::take(&mut files).into_iter().collect(),
                };
                if changes.send(batch).is_err() {
                    return;
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
