use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::Path;

use axle_boundaries::Import;
use axle_imports::EXTENSIONS;
use axle_paths::RelativePath;
use axle_repository::{Folders, Workspace};
use axle_task_graph::{Changed, Impact};

use crate::imports::resolved;

const COMPILED: [(&str, &[&str]); 4] = [
    ("js", &["ts", "tsx"]),
    ("jsx", &["tsx"]),
    ("mjs", &["mts"]),
    ("cjs", &["cts"]),
];

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Node {
    File(String),
    Package(usize),
}

struct Graph<'a> {
    workspace: &'a Workspace,
    folders: Folders<'a>,
    imports: BTreeMap<String, Vec<Node>>,
    importers: HashMap<Node, Vec<String>>,
}

#[must_use]
pub fn impact(workspace: &Workspace, changed: Changed) -> Impact {
    let graph = Graph::new(workspace, &changed);
    let mut reaches: BTreeMap<String, BTreeSet<RelativePath>> = BTreeMap::new();
    for file in &changed.files {
        for reached in graph.reaching(file.as_str()) {
            reaches.entry(reached).or_default().insert(file.clone());
        }
    }
    let missing = changed
        .files
        .iter()
        .filter(|file| !workspace.root.join(file.as_str()).exists())
        .cloned()
        .collect();
    Impact {
        changed,
        reaches,
        missing,
    }
}

#[must_use]
pub fn trace(workspace: &Workspace, changed: &Changed, file: &str) -> Option<Vec<String>> {
    Graph::new(workspace, changed).trace(changed, file)
}

#[must_use]
pub fn watched(workspace: &Workspace, files: &[String]) -> Changed {
    let lockfiles = workspace.package_manager.lockfiles();
    let locked = |file: &str| {
        lockfiles.contains(&file)
            || workspace
                .plugin_lockfiles
                .iter()
                .any(|found| found.file == file)
    };
    Changed {
        everything: files.iter().any(|file| locked(file)),
        files: files
            .iter()
            .map(|file| RelativePath::new(Path::new(file)))
            .collect(),
        lockfile: Vec::new(),
    }
}

impl<'a> Graph<'a> {
    fn new(workspace: &'a Workspace, changed: &Changed) -> Self {
        let scanned = axle_imports::imports(&workspace.root);
        let known: HashSet<&str> = scanned
            .keys()
            .map(String::as_str)
            .chain(changed.files.iter().map(RelativePath::as_str))
            .collect();
        let positions = workspace.positions();
        let mut imports = BTreeMap::new();
        let mut importers: HashMap<Node, Vec<String>> = HashMap::new();
        for (file, specifiers) in &scanned {
            let mut targets = Vec::new();
            for specifier in specifiers {
                let target = match axle_boundaries::import(specifier) {
                    Import::Relative(relative) => {
                        let relative = relative.split(['?', '#']).next().unwrap_or_default();
                        resolved(file, relative).map(|path| Node::File(found(&known, path)))
                    }
                    Import::Package(name) => positions.get(name).copied().map(Node::Package),
                    Import::Other => None,
                };
                if let Some(target) = target
                    && !targets.contains(&target)
                {
                    importers
                        .entry(target.clone())
                        .or_default()
                        .push(file.clone());
                    targets.push(target);
                }
            }
            imports.insert(file.clone(), targets);
        }
        Self {
            workspace,
            folders: workspace.folders(),
            imports,
            importers,
        }
    }

    fn reaching(&self, file: &str) -> Vec<String> {
        let start = Node::File(file.to_owned());
        let mut seen = HashSet::from([start.clone()]);
        let mut queue = VecDeque::from([start]);
        let mut found = Vec::new();
        while let Some(node) = queue.pop_front() {
            let mut before: Vec<Node> = self
                .importers
                .get(&node)
                .into_iter()
                .flatten()
                .map(|importer| Node::File(importer.clone()))
                .collect();
            if let Node::File(path) = &node {
                if self.imports.contains_key(path) {
                    found.push(path.clone());
                }
                before.extend(self.folders.owner(path).map(Node::Package));
            }
            for node in before {
                if seen.insert(node.clone()) {
                    queue.push_back(node);
                }
            }
        }
        found
    }

    fn trace(&self, changed: &Changed, file: &str) -> Option<Vec<String>> {
        let changed: HashSet<&str> = changed.files.iter().map(RelativePath::as_str).collect();
        let start = Node::File(file.to_owned());
        let mut parents: HashMap<Node, Option<Node>> = HashMap::from([(start.clone(), None)]);
        let mut queue = VecDeque::from([start]);
        while let Some(node) = queue.pop_front() {
            if let Node::File(path) = &node
                && changed.contains(path.as_str())
            {
                return Some(self.chain(&parents, node));
            }
            let after: Vec<Node> = match &node {
                Node::File(path) => self.imports.get(path).cloned().unwrap_or_default(),
                Node::Package(package) => self
                    .imports
                    .keys()
                    .map(String::as_str)
                    .chain(changed.iter().copied())
                    .filter(|path| self.folders.owner(path) == Some(*package))
                    .map(|path| Node::File(path.to_owned()))
                    .collect(),
            };
            for next in after {
                if !parents.contains_key(&next) {
                    parents.insert(next.clone(), Some(node.clone()));
                    queue.push_back(next);
                }
            }
        }
        None
    }

    fn chain(&self, parents: &HashMap<Node, Option<Node>>, last: Node) -> Vec<String> {
        let mut chain = Vec::new();
        let mut next = Some(last);
        while let Some(node) = next {
            chain.push(match &node {
                Node::File(path) => path.clone(),
                Node::Package(package) => self.workspace.packages[*package].name.clone(),
            });
            next = parents.get(&node).cloned().flatten();
        }
        chain.reverse();
        chain
    }
}

fn found(known: &HashSet<&str>, path: String) -> String {
    if known.contains(path.as_str()) {
        return path;
    }
    let compiled = COMPILED.iter().find_map(|(extension, sources)| {
        let stem = path.strip_suffix(extension)?.strip_suffix('.')?;
        sources
            .iter()
            .map(|source| format!("{stem}.{source}"))
            .find(|candidate| known.contains(candidate.as_str()))
    });
    compiled
        .or_else(|| {
            EXTENSIONS
                .iter()
                .map(|extension| format!("{path}.{extension}"))
                .chain(
                    EXTENSIONS
                        .iter()
                        .map(|extension| format!("{path}/index.{extension}")),
                )
                .find(|candidate| known.contains(candidate.as_str()))
        })
        .unwrap_or(path)
}
