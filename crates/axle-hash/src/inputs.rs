use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::hash::BuildHasher;
use std::path::Path;
use std::time::UNIX_EPOCH;

use axle_globwalk::Matcher;
use axle_repository::{Kind, Workspace};
use axle_task_graph::{Globals, Plan, Task, TaskKind};
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::files::{FileId, Files, Reader, hex, produced};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Hash(String);

const ALWAYS: [&str; 2] = ["package.json", "axle.toml"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Runtime {
    pub os: String,
    pub arch: String,
    pub package_manager: String,
    pub node: Option<String>,
    pub axle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inputs {
    pub task: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    pub arguments: Vec<String>,
    pub files: BTreeMap<String, FileId>,
    pub uses: BTreeSet<String>,
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub commands: BTreeMap<String, String>,
    pub dependencies: BTreeMap<String, Hash>,
    pub runtime: Runtime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub dependencies: Vec<String>,
    pub outputs: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy)]
pub struct Lockfile<'a> {
    pub file: &'a str,
    pub uses: Option<&'a [BTreeSet<String>]>,
}

#[derive(Debug, Clone, Default)]
pub struct Extra {
    pub env: BTreeMap<String, String>,
    pub files: Vec<String>,
    pub commands: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Footprint {
    pub key: String,
    pub read: BTreeSet<String>,
    pub known: BTreeSet<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Declared {
    pub files: BTreeSet<String>,
    pub narrowed: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub workspace: &'a Workspace,
    pub files: &'a Files,
    pub lockfile: Option<Lockfile<'a>>,
    pub runtime: &'a Runtime,
    pub arguments: &'a [String],
    pub footprints: Option<&'a BTreeMap<String, Footprint>>,
}

impl Hash {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        is_hash(text).then(|| Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Hash {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if is_hash(&text) {
            Ok(Self(text))
        } else {
            Err("a hash is 64 lowercase hexadecimal characters".to_owned())
        }
    }
}

impl From<Hash> for String {
    fn from(hash: Hash) -> Self {
        hash.0
    }
}

fn is_hash(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl fmt::Display for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Runtime {
    #[must_use]
    pub fn new(package_manager: &str, node: Option<String>) -> Self {
        Self {
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            package_manager: package_manager.to_owned(),
            node,
            axle: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }
}

impl Inputs {
    #[must_use]
    pub fn hash(&self) -> Hash {
        let encoded = serde_json::to_vec(self).expect("inputs always serialize to JSON");
        Hash(blake3::hash(&encoded).to_hex().to_string())
    }
}

#[must_use]
pub fn digest(value: &str) -> String {
    hex(&blake3::hash(value.as_bytes()).as_bytes()[..16])
}

struct Sources<'a> {
    context: &'a Context<'a>,
    owners: Vec<Option<usize>>,
    lockfiles: HashSet<usize>,
    own: Vec<Vec<usize>>,
    outside: Vec<usize>,
    positions: HashMap<&'a str, usize>,
    dependencies: Vec<Vec<usize>>,
}

impl<'a> Sources<'a> {
    fn new(context: &'a Context<'a>, global: Option<&'a Globals>) -> Self {
        let packages = &context.workspace.packages;
        let read = context
            .lockfile
            .filter(|lockfile| lockfile.uses.is_some())
            .map(|lockfile| lockfile.file);
        let folders = context.workspace.folders();
        let mut own = vec![Vec::new(); packages.len()];
        let mut outside = Vec::new();
        let mut owners = Vec::with_capacity(context.files.entries().len());
        let mut lockfiles = HashSet::new();
        for (position, (path, _)) in context.files.entries().iter().enumerate() {
            let owner = folders.owner(path.as_str());
            owners.push(owner);
            if Some(path.as_str()) == read
                || context
                    .workspace
                    .plugin_lockfiles
                    .iter()
                    .any(|lockfile| lockfile.file == path.as_str())
            {
                lockfiles.insert(position);
                continue;
            }
            match owner {
                Some(package) => own[package].push(position),
                None if global.is_none_or(|global| global.matches(path.as_str())) => {
                    outside.push(position);
                }
                None => {}
            }
        }
        let positions = context.workspace.positions();
        let dependencies = context.workspace.dependencies();
        Self {
            context,
            owners,
            lockfiles,
            own,
            outside,
            positions,
            dependencies,
        }
    }

    fn declared(&self, task: &Task) -> Vec<usize> {
        let Some(inputs) = &task.inputs else {
            return Vec::new();
        };
        let entries = self.context.files.entries();
        let candidates: Vec<usize> = match inputs.owners() {
            Some(owners) => owners
                .iter()
                .flat_map(|&owner| self.own[owner].iter().copied())
                .collect(),
            None => (0..entries.len())
                .filter(|position| !self.lockfiles.contains(position))
                .collect(),
        };
        candidates
            .into_iter()
            .filter(|&position| inputs.matches(entries[position].0.as_str(), self.owners[position]))
            .chain(self.outside.iter().copied())
            .collect()
    }

    fn gather(&self, task: &Task) -> (BTreeMap<String, FileId>, BTreeSet<String>) {
        let entries = self.context.files.entries();
        let mut chosen = self.declared(task);
        let mut used = BTreeSet::new();
        let collect = |chosen: Vec<usize>| {
            chosen
                .into_iter()
                .map(|position| {
                    let (path, id) = &entries[position];
                    (path.as_str().to_owned(), id.clone())
                })
                .collect()
        };
        let Some(&package) = self.positions.get(task.id.package.as_str()) else {
            if task.inputs.is_none() {
                chosen.extend(0..entries.len());
            }
            return (collect(chosen), used);
        };
        let packages = &self.context.workspace.packages;
        let through_every = task.config.depends_on().is_some_and(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry.strip_prefix('^'))
                .any(|wanted| {
                    packages
                        .iter()
                        .all(|package| !package.scripts.iter().any(|script| script == wanted))
                })
        });
        let offset = usize::from(self.context.workspace.kind == Kind::Monorepo);
        let resolved = self.context.lockfile.and_then(|lockfile| lockfile.uses);
        if task.inputs.is_none() {
            chosen.extend(&self.outside);
        }
        let mut seen = vec![false; packages.len()];
        let mut stack = vec![package];
        while let Some(current) = stack.pop() {
            if std::mem::replace(&mut seen[current], true) {
                continue;
            }
            if task.inputs.is_none() {
                chosen.extend(&self.own[current]);
            }
            used.extend(packages[current].resolved.iter().cloned());
            if let Some(uses) = resolved.and_then(|uses| uses.get(offset + current)) {
                used.extend(uses.iter().cloned());
            }
            stack.extend(self.dependencies[current].iter().copied().filter(|&next| {
                through_every || !packages[next].scripts.contains(&task.id.script)
            }));
        }
        if let (Some(root), 1) = (resolved.and_then(<[_]>::first), offset) {
            used.extend(root.iter().cloned());
        }
        (collect(chosen), used)
    }

    fn narrow(&self, footprint: &Footprint, files: &mut BTreeMap<String, FileId>) {
        files.retain(|path, _| {
            footprint.read.contains(path)
                || !footprint.known.contains(path)
                || ALWAYS.contains(&path.rsplit('/').next().unwrap_or(path))
        });
        for (position, (path, id)) in self.context.files.entries().iter().enumerate() {
            if footprint.read.contains(path.as_str()) && !self.lockfiles.contains(&position) {
                files
                    .entry(path.as_str().to_owned())
                    .or_insert_with(|| id.clone());
            }
        }
    }
}

#[must_use]
pub fn footprint_key(inputs: &Inputs) -> String {
    digest(
        &serde_json::json!([
            inputs.command,
            inputs.variant,
            inputs.arguments,
            inputs.runtime.os
        ])
        .to_string(),
    )
}

pub fn inputs(
    context: &Context<'_>,
    plan: &Plan,
    extras: &[Extra],
) -> Result<Vec<Option<Inputs>>, Error> {
    footprinted(context, plan, extras).map(|found| found.inputs)
}

#[derive(Debug)]
pub struct Footprinted {
    pub inputs: Vec<Option<Inputs>>,
    pub declared: Vec<Option<Declared>>,
}

pub fn footprinted(
    context: &Context<'_>,
    plan: &Plan,
    extras: &[Extra],
) -> Result<Footprinted, Error> {
    let sources = Sources::new(context, plan.global.as_ref());
    let pending = pending(plan);
    let reader = context.files.reader();
    let mut found: Vec<Option<Inputs>> = Vec::with_capacity(plan.tasks.len());
    let mut hashes: Vec<Option<Hash>> = Vec::with_capacity(plan.tasks.len());
    let mut declared: Vec<Option<Declared>> = Vec::with_capacity(plan.tasks.len());
    for (place, task) in plan.tasks.iter().enumerate() {
        if task.kind == TaskKind::LongRunning {
            found.push(None);
            hashes.push(None);
            declared.push(None);
            continue;
        }
        let (mut files, uses) = sources.gather(task);
        let recorded = context
            .footprints
            .and_then(|footprints| footprints.get(&task.id.to_string()))
            .filter(|_| pending[place].is_none())
            .filter(|footprint| {
                let shape = task_inputs(
                    context,
                    task,
                    &Extra::default(),
                    (BTreeMap::new(), BTreeSet::new()),
                    BTreeMap::new(),
                );
                footprint.key == footprint_key(&shape)
            });
        declared.push(context.footprints.map(|_| Declared {
            files: files.keys().cloned().collect(),
            narrowed: recorded.is_some(),
        }));
        if let Some(footprint) = recorded {
            sources.narrow(footprint, &mut files);
        }
        leave_out_outputs(context.files, task, &mut files);
        let extra = extras.get(place).cloned().unwrap_or_default();
        for path in &extra.files {
            if let Some(id) = reader.read(&context.workspace.root, path)? {
                files.insert(path.clone(), id);
            }
        }
        let dependencies = if pending[place].is_none() {
            task.waits_for
                .iter()
                .filter_map(|&dependency| {
                    hashes[dependency]
                        .clone()
                        .map(|hash| (plan.tasks[dependency].id.to_string(), hash))
                })
                .collect()
        } else {
            BTreeMap::new()
        };
        let inputs = task_inputs(context, task, &extra, (files, uses), dependencies);
        hashes.push(pending[place].is_none().then(|| inputs.hash()));
        found.push(Some(inputs));
    }
    Ok(Footprinted {
        inputs: found,
        declared,
    })
}

fn leave_out_outputs(files: &Files, task: &Task, chosen: &mut BTreeMap<String, FileId>) {
    let Some(matcher) = task
        .config
        .outputs_from_root(task.folder.as_str())
        .and_then(|globs| Matcher::new(globs.iter().map(String::as_str)).ok())
    else {
        return;
    };
    chosen.retain(|path, _| !(files.untracked(path) && matcher.matches(path)));
}

fn task_inputs(
    context: &Context<'_>,
    task: &Task,
    extra: &Extra,
    (files, uses): (BTreeMap<String, FileId>, BTreeSet<String>),
    dependencies: BTreeMap<String, Hash>,
) -> Inputs {
    let given: &[String] = if task.requested {
        context.arguments
    } else {
        &[]
    };
    Inputs {
        task: task.id.to_string(),
        command: task
            .config
            .command
            .as_ref()
            .map(|command| command.value.clone()),
        variant: task.variant.clone(),
        arguments: task
            .config
            .arguments()
            .iter()
            .chain(given)
            .cloned()
            .collect(),
        files,
        uses,
        env: extra
            .env
            .iter()
            .map(|(name, value)| (name.clone(), digest(value)))
            .collect(),
        commands: extra
            .commands
            .iter()
            .map(|(command, output)| (command.clone(), digest(output)))
            .collect(),
        dependencies,
        runtime: context.runtime.clone(),
    }
}

#[must_use]
pub fn pending(plan: &Plan) -> Vec<Option<Pending>> {
    let mut late = vec![false; plan.tasks.len()];
    plan.tasks
        .iter()
        .enumerate()
        .map(|(place, task)| {
            let outputs = task.inputs.as_ref().is_some_and(|inputs| inputs.outputs);
            late[place] = outputs || task.waits_for.iter().any(|&dependency| late[dependency]);
            late[place].then(|| Pending {
                dependencies: task
                    .waits_for
                    .iter()
                    .map(|&dependency| plan.tasks[dependency].id.to_string())
                    .collect(),
                outputs: outputs.then(|| {
                    task.waits_for
                        .iter()
                        .flat_map(|&dependency| {
                            let other = &plan.tasks[dependency];
                            other
                                .config
                                .outputs_from_root(other.folder.as_str())
                                .unwrap_or_default()
                        })
                        .collect()
                }),
            })
        })
        .collect()
}

pub fn settle<S: BuildHasher>(
    root: &Path,
    reader: Reader,
    inputs: &Inputs,
    pending: &Pending,
    known: &HashMap<String, Hash, S>,
) -> Result<Inputs, Error> {
    let mut settled = inputs.clone();
    match &pending.outputs {
        Some(globs) => {
            for path in produced(root, globs)? {
                if let Some(id) = reader.read(root, &path)? {
                    settled.files.insert(path, id);
                }
            }
        }
        None => {
            for id in &pending.dependencies {
                if let Some(hash) = known.get(id) {
                    settled.dependencies.insert(id.clone(), hash.clone());
                }
            }
        }
    }
    Ok(settled)
}

#[derive(Serialize, Deserialize)]
struct Remembered {
    program: String,
    version: String,
}

#[must_use]
pub fn node_version(program: &Path, remembered: Option<&Path>) -> Option<String> {
    let metadata = fs::metadata(program).ok()?;
    let modified = metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let key = digest(&format!(
        "{}\0{}\0{modified}",
        program.display(),
        metadata.len()
    ));
    let known: Option<Remembered> = remembered
        .and_then(|file| fs::read(file).ok())
        .and_then(|text| serde_json::from_slice(&text).ok());
    if let Some(known) = known.filter(|known| known.program == key) {
        return Some(known.version);
    }
    let output = std::process::Command::new(program)
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if version.is_empty() {
        return None;
    }
    if let Some(file) = remembered {
        let text = serde_json::to_vec(&Remembered {
            program: key,
            version: version.clone(),
        })
        .expect("two strings always serialize to JSON");
        let _ = file.parent().map(fs::create_dir_all);
        let _ = fs::write(file, text);
    }
    Some(version)
}
