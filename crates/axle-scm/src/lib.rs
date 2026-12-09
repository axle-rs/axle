mod error;

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;

use axle_paths::RelativePath;

pub use error::Error;

const BASE_VARIABLE: &str = "AXLE_SCM_BASE";
const HEAD_VARIABLE: &str = "AXLE_SCM_HEAD";
const PULL_REQUEST_VARIABLES: [&str; 5] = [
    "GITHUB_BASE_REF",
    "CI_MERGE_REQUEST_TARGET_BRANCH_NAME",
    "BITBUCKET_PR_DESTINATION_BRANCH",
    "SYSTEM_PULLREQUEST_TARGETBRANCH",
    "BUILDKITE_PULL_REQUEST_BASE_BRANCH",
];
const DEFAULT_BASES: [&str; 4] = ["main", "origin/main", "master", "origin/master"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Option(&'static str),
    Variable(&'static str),
    PullRequest,
    Setting,
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub name: String,
    pub source: Source,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comparison {
    pub base: Option<Reference>,
    pub head: Option<Reference>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Changes {
    pub base: String,
    pub head: Option<String>,
    pub files: Vec<RelativePath>,
    pub shallow: bool,
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Option(option) => write!(f, "from {option}"),
            Self::Variable(name) => write!(f, "from {name}"),
            Self::PullRequest => f.write_str("the pull request's target branch"),
            Self::Setting => f.write_str("from base in axle.toml"),
            Self::Default => f.write_str("the default"),
        }
    }
}

impl Comparison {
    #[must_use]
    pub fn new(
        base: Option<String>,
        head: Option<String>,
        variable: impl Fn(&str) -> Option<String>,
    ) -> Self {
        let set = |name: &str| variable(name).filter(|value| !value.is_empty());
        let given = |value: Option<String>, option: &'static str, name: &'static str| {
            value
                .map(|value| Reference {
                    name: value,
                    source: Source::Option(option),
                })
                .or_else(|| {
                    set(name).map(|value| Reference {
                        name: value,
                        source: Source::Variable(name),
                    })
                })
        };
        let base = given(base, "--base", BASE_VARIABLE).or_else(|| {
            PULL_REQUEST_VARIABLES
                .iter()
                .find_map(|name| set(name))
                .map(|branch| Reference {
                    name: format!(
                        "origin/{}",
                        branch.strip_prefix("refs/heads/").unwrap_or(&branch)
                    ),
                    source: Source::PullRequest,
                })
        });
        Self {
            base,
            head: given(head, "--head", HEAD_VARIABLE),
        }
    }
}

enum Attempt {
    Found(Vec<RelativePath>),
    Shallow,
    Missing(Reference),
}

pub fn changes(root: &Path, comparison: &Comparison) -> Result<Changes, Error> {
    let head = comparison.head.as_ref();
    thread::scope(|scope| {
        let untracked = head.is_none().then(|| {
            scope.spawn(|| git(root, &["ls-files", "--others", "--exclude-standard", "-z"]))
        });
        let (base, attempt) = match &comparison.base {
            Some(base) => (base.name.clone(), compare(root, base, head)?),
            None => default_base(root, head)?,
        };
        let (files, shallow) = match attempt {
            Attempt::Found(mut files) => {
                if let Some(untracked) = untracked {
                    let output = joined(untracked)?;
                    files.extend(paths(&output.stdout));
                }
                files.sort();
                files.dedup();
                (files, false)
            }
            Attempt::Shallow => (Vec::new(), true),
            Attempt::Missing(reference) => {
                return Err(Error::MissingReference {
                    reference,
                    shallow: false,
                });
            }
        };
        Ok(Changes {
            base,
            head: head.map(|head| head.name.clone()),
            files,
            shallow,
        })
    })
}

fn default_base(root: &Path, head: Option<&Reference>) -> Result<(String, Attempt), Error> {
    for name in default_bases(root)? {
        let base = Reference {
            name,
            source: Source::Default,
        };
        match compare(root, &base, head)? {
            Attempt::Missing(missing) if missing.source == Source::Default => {}
            attempt => return Ok((base.name, attempt)),
        }
    }
    Err(Error::NoDefaultBase {
        shallow: is_shallow(root)?,
    })
}

fn default_bases(root: &Path) -> Result<Vec<String>, Error> {
    let mut bases = Vec::new();
    let output = run(
        root,
        &[
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ],
    )?;
    if output.status.success() {
        let remote = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if let Some(branch) = remote.strip_prefix("origin/") {
            bases.push(branch.to_owned());
        }
        if !remote.is_empty() {
            bases.push(remote);
        }
    }
    for name in DEFAULT_BASES {
        if !bases.iter().any(|base| base == name) {
            bases.push(name.to_owned());
        }
    }
    Ok(bases)
}

fn compare(root: &Path, base: &Reference, head: Option<&Reference>) -> Result<Attempt, Error> {
    let mut args = vec![
        "diff",
        "--merge-base",
        "--name-only",
        "-z",
        "--no-renames",
        "--relative",
        "--end-of-options",
        &base.name,
    ];
    if let Some(head) = head {
        args.push(&head.name);
    }
    let output = run(root, &args)?;
    if output.status.success() {
        return Ok(Attempt::Found(paths(&output.stdout)));
    }
    let shallow = is_shallow(root)?;
    for reference in std::iter::once(base).chain(head) {
        if !exists(root, &reference.name)? {
            if shallow && reference.source != Source::Default {
                return Err(Error::MissingReference {
                    reference: reference.clone(),
                    shallow,
                });
            }
            return Ok(Attempt::Missing(reference.clone()));
        }
    }
    if shallow {
        return Ok(Attempt::Shallow);
    }
    Err(failed("diff", &output))
}

fn is_shallow(root: &Path) -> Result<bool, Error> {
    let output = run(root, &["rev-parse", "--is-shallow-repository"])?;
    if !output.status.success() {
        return Err(Error::NotARepository {
            folder: root.to_path_buf(),
        });
    }
    Ok(output.stdout.starts_with(b"true"))
}

fn exists(root: &Path, reference: &str) -> Result<bool, Error> {
    let commit = format!("{reference}^{{commit}}");
    let output = run(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &commit,
        ],
    )?;
    Ok(output.status.success())
}

pub fn read_at_base(root: &Path, changes: &Changes, file: &str) -> Result<Option<String>, Error> {
    let head = changes.head.as_deref().unwrap_or("HEAD");
    let output = git(
        root,
        &["merge-base", "--end-of-options", &changes.base, head],
    )?;
    let base = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    show(root, &base, file)
}

pub fn read_at_head(root: &Path, changes: &Changes, file: &str) -> Result<Option<String>, Error> {
    match &changes.head {
        Some(head) => show(root, head, file),
        None => match fs::read_to_string(root.join(file)) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(Error::Failed {
                command: format!("reading {file}"),
                message: error.to_string(),
            }),
        },
    }
}

fn show(root: &Path, revision: &str, file: &str) -> Result<Option<String>, Error> {
    let output = run(
        root,
        &["show", "--end-of-options", &format!("{revision}:./{file}")],
    )?;
    Ok(output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned()))
}

fn git(root: &Path, args: &[&str]) -> Result<Output, Error> {
    let output = run(root, args)?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(failed(subcommand(args), &output))
    }
}

pub fn run(root: &Path, args: &[&str]) -> Result<Output, Error> {
    Command::new("git")
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| not_run(args, &error))
}

fn not_run(args: &[&str], error: &io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::NotFound => Error::GitMissing,
        _ => Error::Failed {
            command: format!("git {}", subcommand(args)),
            message: error.to_string(),
        },
    }
}

pub fn blobs(root: &Path, paths: &[&str]) -> Result<Vec<String>, Error> {
    let args = ["hash-object", "--stdin-paths"];
    let mut listed = String::new();
    for path in paths {
        quoted(path, &mut listed);
        listed.push('\n');
    }
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            let stdin = child.stdin.take();
            thread::scope(|scope| {
                scope.spawn(move || stdin.map(|mut stdin| stdin.write_all(listed.as_bytes())));
                child.wait_with_output()
            })
        })
        .map_err(|error| not_run(&args, &error))?;
    if !output.status.success() {
        return Err(failed("hash-object", &output));
    }
    let ids: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_owned)
        .collect();
    if ids.len() != paths.len() {
        return Err(Error::Failed {
            command: "git hash-object".to_owned(),
            message: format!("it hashed {} of {} files", ids.len(), paths.len()),
        });
    }
    Ok(ids)
}

fn quoted(path: &str, into: &mut String) {
    into.push('"');
    for character in path.chars() {
        match character {
            '"' | '\\' => {
                into.push('\\');
                into.push(character);
            }
            '\n' => into.push_str("\\n"),
            '\r' => into.push_str("\\r"),
            '\t' => into.push_str("\\t"),
            other => into.push(other),
        }
    }
    into.push('"');
}

fn failed(command: &str, output: &Output) -> Error {
    let message = String::from_utf8_lossy(&output.stderr);
    let message = message
        .lines()
        .map(|line| line.trim_start_matches("fatal: ").trim())
        .find(|line| !line.is_empty())
        .unwrap_or("it gave no reason");
    Error::Failed {
        command: format!("git {command}"),
        message: message.to_owned(),
    }
}

fn paths(output: &[u8]) -> Vec<RelativePath> {
    entries(output)
        .map(|path| RelativePath::new(Path::new(&*path)))
        .collect()
}

fn joined(listing: thread::ScopedJoinHandle<'_, Result<Output, Error>>) -> Result<Output, Error> {
    listing.join().unwrap_or_else(|_| {
        Err(Error::Failed {
            command: "git ls-files".to_owned(),
            message: "it stopped unexpectedly".to_owned(),
        })
    })
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Index {
    pub files: Vec<Tracked>,
    pub changed: Vec<RelativePath>,
    pub removed: Vec<RelativePath>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tracked {
    pub path: RelativePath,
    pub id: String,
    pub executable: bool,
}

const EXECUTABLE: &str = "100755";

pub fn index(root: &Path) -> Result<Index, Error> {
    thread::scope(|scope| {
        let changes = scope.spawn(|| {
            run(
                root,
                &[
                    "ls-files",
                    "-z",
                    "-t",
                    "--modified",
                    "--deleted",
                    "--others",
                    "--exclude-standard",
                ],
            )
        });
        let staged = run(root, &["ls-files", "-z", "--stage"])?;
        if !staged.status.success() {
            is_shallow(root)?;
            return Err(failed("ls-files", &staged));
        }
        let changes = joined(changes)?;
        if !changes.status.success() {
            return Err(failed("ls-files", &changes));
        }
        let mut index = Index::default();
        add_staged(&mut index, &staged.stdout);
        add_changed(&mut index, &changes.stdout);
        Ok(index)
    })
}

fn add_staged(index: &mut Index, listing: &[u8]) {
    for entry in entries(listing) {
        let Some((details, path)) = entry.split_once('\t') else {
            continue;
        };
        let mut details = details.split(' ');
        let (Some(mode), Some(id), Some(stage)) = (details.next(), details.next(), details.next())
        else {
            continue;
        };
        let path = RelativePath::new(Path::new(path));
        if stage == "0" {
            index.files.push(Tracked {
                path,
                id: id.to_owned(),
                executable: mode == EXECUTABLE,
            });
        } else {
            index.changed.push(path);
        }
    }
}

fn add_changed(index: &mut Index, listing: &[u8]) {
    for entry in entries(listing) {
        let Some((tag, path)) = entry.split_once(' ') else {
            continue;
        };
        if path.ends_with('/') {
            continue;
        }
        let path = RelativePath::new(Path::new(path));
        if tag == "R" {
            index.removed.push(path);
        } else {
            index.changed.push(path);
        }
    }
    for list in [&mut index.changed, &mut index.removed] {
        list.sort();
        list.dedup();
    }
    index
        .changed
        .retain(|path| index.removed.binary_search(path).is_err());
}

fn entries(output: &[u8]) -> impl Iterator<Item = std::borrow::Cow<'_, str>> {
    output
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
        .map(String::from_utf8_lossy)
}

fn subcommand<'a>(args: &[&'a str]) -> &'a str {
    args.first().copied().unwrap_or_default()
}
