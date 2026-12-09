mod affected;
mod error;
mod filter;
mod inputs;
mod selection;
mod shard;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use axle_config::{Config, Source, Sourced};
use axle_paths::RelativePath;
use axle_repository::{Package, Workspace, closest};

pub use affected::{Cause, Changed, Explained, Reason, affected};
pub use error::{Error, Warning};
pub use inputs::{Globals, Inputs};
pub use selection::{All, Impact, Selection, Test};
pub use shard::Shard;

use selection::Selector;

pub const ROOT: &str = "//";
const LONG_RUNNING: [&str; 5] = ["dev", "start", "serve", "preview", "watch"];
pub const EXEC: &str = "exec";

#[derive(Debug, Clone, Default)]
pub struct Request {
    pub tasks: Vec<String>,
    pub filters: Vec<String>,
    pub only: bool,
    pub affected: Option<Vec<bool>>,
    pub changed: HashMap<Range, Vec<bool>>,
    pub changes: Option<Changed>,
    pub impact: Option<Arc<Impact>>,
    pub variant: Option<String>,
    pub shard: Option<Shard>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Range {
    pub base: String,
    pub head: Option<String>,
}

pub fn ranges(filters: &[String]) -> Result<Vec<Range>, Error> {
    filter::ranges(filters)
}

pub fn package(workspace: &Workspace, name: &str) -> Result<usize, Error> {
    let names = || {
        workspace
            .packages
            .iter()
            .map(|package| package.name.as_str())
    };
    names()
        .position(|candidate| candidate == name)
        .ok_or_else(|| Error::UnknownPackage {
            name: name.to_owned(),
            closest: closest::to(name, names()),
        })
}

#[derive(Debug)]
pub struct Plan {
    pub tasks: Vec<Task>,
    pub global: Option<Globals>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug)]
pub struct Task {
    pub id: TaskId,
    pub folder: RelativePath,
    pub waits_for: Vec<usize>,
    pub with: Vec<usize>,
    pub kind: TaskKind,
    pub requested: bool,
    pub variant: Option<String>,
    pub inputs: Option<Inputs>,
    pub selection: Option<Selection>,
    pub config: axle_config::Task,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TaskId {
    pub package: String,
    pub script: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    Script,
    LongRunning,
}

impl Plan {
    #[must_use]
    pub fn names_files(&self) -> bool {
        self.tasks.iter().any(|task| task.selection.is_some())
    }

    #[must_use]
    pub fn names_before(&self, task: &Task) -> Vec<String> {
        task.waits_for
            .iter()
            .map(|place| self.tasks[*place].id.to_string())
            .collect()
    }

    #[must_use]
    pub fn keep(self, kept: &[bool]) -> Self {
        let mut places = Vec::with_capacity(kept.len());
        let mut next = 0;
        for &keep in kept {
            places.push(keep.then_some(next));
            next += usize::from(keep);
        }
        let moved = |list: &[usize]| -> Vec<usize> {
            list.iter()
                .filter_map(|other| places.get(*other).copied().flatten())
                .collect()
        };
        let tasks = self
            .tasks
            .into_iter()
            .zip(kept)
            .filter(|(_, keep)| **keep)
            .map(|(task, _)| Task {
                waits_for: moved(&task.waits_for),
                with: moved(&task.with),
                ..task
            })
            .collect();
        Self {
            tasks,
            global: self.global,
            warnings: self.warnings,
        }
    }
}

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.package, self.script)
    }
}

#[must_use]
pub fn kind(script: &str, config: &axle_config::Task) -> TaskKind {
    if config
        .persistent()
        .unwrap_or_else(|| LONG_RUNNING.contains(&script))
    {
        TaskKind::LongRunning
    } else {
        TaskKind::Script
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Node {
    package: Option<usize>,
    script: String,
}

struct Picked<'s, 'w> {
    requested: bool,
    selector: Option<&'s mut Selector<'w>>,
    shard: Option<Shard>,
}

struct Builder<'a> {
    workspace: &'a Workspace,
    config: &'a Config,
    variant: Option<&'a str>,
    dependencies: &'a [Vec<usize>],
    nodes: Vec<Node>,
    settings: Vec<axle_config::Task>,
    positions: HashMap<Node, usize>,
    waits_for: Vec<Vec<usize>>,
    with: Vec<Vec<usize>>,
}

#[derive(Debug)]
pub struct Selected {
    pub packages: Vec<bool>,
    pub warnings: Vec<Warning>,
}

pub fn select(workspace: &Workspace, request: &Request) -> Result<Selected, Error> {
    chosen(workspace, &workspace.dependencies(), request, true)
}

fn chosen(
    workspace: &Workspace,
    dependencies: &[Vec<usize>],
    request: &Request,
    by_package: bool,
) -> Result<Selected, Error> {
    let mut selection = filter::select(
        &workspace.packages,
        dependencies,
        &request.filters,
        &request.changed,
    )?;
    if by_package && let Some(affected) = &request.affected {
        for (selected, affected) in selection.packages.iter_mut().zip(affected) {
            *selected &= affected;
        }
    }
    Ok(Selected {
        packages: selection.packages,
        warnings: selection.warnings,
    })
}

pub fn plan(workspace: &Workspace, config: &Config, request: &Request) -> Result<Plan, Error> {
    planned(workspace, config, request, false)
}

pub fn plan_tests(
    workspace: &Workspace,
    config: &Config,
    request: &Request,
) -> Result<Plan, Error> {
    planned(workspace, config, request, true)
}

fn planned(
    workspace: &Workspace,
    config: &Config,
    request: &Request,
    every: bool,
) -> Result<Plan, Error> {
    let dependencies = workspace.dependencies();
    let by_task = request.changes.as_ref().filter(|_| by_task(config));
    let selection = chosen(workspace, &dependencies, request, by_task.is_none())?;
    let mut warnings = selection.warnings;
    let mut nodes = requested(
        workspace,
        &request.tasks,
        &selection.packages,
        &mut warnings,
    )?;
    let global = Globals::of(config);
    if let Some(changed) = by_task {
        let mut probe = Builder::new(workspace, config, request.variant.as_deref(), &dependencies);
        for node in &nodes {
            probe.add(node.clone());
        }
        probe.connect(false)?;
        let causes = probe.causes(changed, global.as_ref(), true);
        nodes.retain(|node| causes[probe.positions[node]].is_some());
    }
    let mut builder = Builder::new(workspace, config, request.variant.as_deref(), &dependencies);
    for node in nodes {
        builder.add(node);
    }
    let requested = builder.nodes.len();
    builder.connect(request.only)?;
    builder.check_variant(requested)?;
    builder.check_ready()?;
    builder.check_outputs()?;
    let mut selector = request
        .impact
        .as_deref()
        .map(|impact| Selector::new(workspace, impact, global.as_ref(), every));
    let tasks = builder.ordered(requested, selector.as_mut(), request.shard)?;
    drop(selector);
    let plan = Plan {
        tasks,
        global,
        warnings,
    };
    Ok(match request.shard {
        Some(chosen) => shard::keep(plan, chosen),
        None => plan,
    })
}

pub fn exec(
    workspace: &Workspace,
    config: &Config,
    request: &Request,
    command: &[String],
) -> Result<Plan, Error> {
    let dependencies = workspace.dependencies();
    let selection = chosen(workspace, &dependencies, request, true)?;
    let from = Source::Flag(EXEC);
    let settings = axle_config::Task {
        command: command
            .first()
            .map(|program| Sourced::new(program.clone(), from.clone())),
        arguments: command
            .get(1..)
            .filter(|rest| !rest.is_empty())
            .map(|rest| Sourced::new(rest.to_vec(), from.clone())),
        cache: Some(Sourced::new(false, from)),
        ..axle_config::Task::default()
    };
    let mut builder = Builder::new(workspace, config, None, &dependencies);
    for (package, _) in selection
        .packages
        .iter()
        .enumerate()
        .filter(|(_, chosen)| **chosen)
    {
        builder.insert(
            Node {
                package: Some(package),
                script: EXEC.to_owned(),
            },
            settings.clone(),
        );
    }
    builder.waits_for = builder
        .nodes
        .iter()
        .map(|node| builder.chosen_below(node.package.unwrap_or_default()))
        .collect();
    builder.with = vec![Vec::new(); builder.nodes.len()];
    let requested = builder.nodes.len();
    Ok(Plan {
        tasks: builder.ordered(requested, None, None)?,
        global: None,
        warnings: selection.warnings,
    })
}

pub fn why(
    workspace: &Workspace,
    config: &Config,
    task: &str,
    changed: &Changed,
) -> Result<Option<Explained>, Error> {
    let Some((package, script)) = split(task)? else {
        return Err(Error::InvalidTask {
            task: task.to_owned(),
        });
    };
    let node = named(workspace, package, script)?;
    let dependencies = workspace.dependencies();
    let mut builder = Builder::new(workspace, config, None, &dependencies);
    builder.add(node);
    builder.connect(false)?;
    let global = Globals::of(config);
    let causes = builder.causes(changed, global.as_ref(), by_task(config));
    Ok(builder.explain(&causes, 0))
}

fn by_task(config: &Config) -> bool {
    config
        .affected
        .as_ref()
        .is_none_or(|affected| affected.value == axle_config::Affected::Tasks)
}

fn requested(
    workspace: &Workspace,
    tasks: &[String],
    selected: &[bool],
    warnings: &mut Vec<Warning>,
) -> Result<Vec<Node>, Error> {
    let packages = &workspace.packages;
    let mut nodes = Vec::new();
    for task in tasks {
        if let Some((package, script)) = split(task)? {
            nodes.push(named(workspace, package, script)?);
            continue;
        }
        if !packages.iter().any(|package| has(package, task)) {
            return Err(unknown_task(workspace, task));
        }
        let mut runs = false;
        for (position, package) in packages.iter().enumerate() {
            if selected[position] && has(package, task) {
                runs = true;
                nodes.push(Node {
                    package: Some(position),
                    script: task.clone(),
                });
            }
        }
        if !runs && selected.contains(&true) {
            warnings.push(Warning::NothingToRun { task: task.clone() });
        }
    }
    Ok(nodes)
}

fn split(task: &str) -> Result<Option<(&str, &str)>, Error> {
    if task.is_empty() || task.starts_with('#') || task.ends_with('#') {
        return Err(Error::InvalidTask {
            task: task.to_owned(),
        });
    }
    Ok(task.split_once('#'))
}

fn push_once(places: &mut Vec<usize>, place: usize) {
    if !places.contains(&place) {
        places.push(place);
    }
}

fn has(package: &Package, script: &str) -> bool {
    package.scripts.iter().any(|name| name == script)
}

fn named(workspace: &Workspace, package: &str, script: &str) -> Result<Node, Error> {
    let (position, scripts) = if package == ROOT {
        (None, &workspace.root_scripts)
    } else {
        let position = self::package(workspace, package)?;
        (Some(position), &workspace.packages[position].scripts)
    };
    if scripts.iter().any(|name| name == script) {
        return Ok(Node {
            package: position,
            script: script.to_owned(),
        });
    }
    Err(Error::UnknownTask {
        task: script.to_owned(),
        package: Some(package.to_owned()),
        closest: closest::to(script, scripts.iter().map(String::as_str)),
    })
}

fn unknown_task(workspace: &Workspace, task: &str) -> Error {
    let closest = if workspace.root_scripts.iter().any(|name| name == task) {
        Some(format!("{ROOT}#{task}"))
    } else {
        let scripts = workspace
            .packages
            .iter()
            .flat_map(|package| &package.scripts);
        closest::to(task, scripts.map(String::as_str))
    };
    Error::UnknownTask {
        task: task.to_owned(),
        package: None,
        closest,
    }
}

impl<'a> Builder<'a> {
    fn new(
        workspace: &'a Workspace,
        config: &'a Config,
        variant: Option<&'a str>,
        dependencies: &'a [Vec<usize>],
    ) -> Self {
        Self {
            workspace,
            config,
            variant,
            dependencies,
            nodes: Vec::new(),
            settings: Vec::new(),
            positions: HashMap::new(),
            waits_for: Vec::new(),
            with: Vec::new(),
        }
    }

    fn add(&mut self, node: Node) -> usize {
        if let Some(position) = self.positions.get(&node) {
            return *position;
        }
        let folder = self.folder(&node);
        let settings = self
            .config
            .task(folder.as_str(), &node.script, self.variant);
        self.insert(node, settings)
    }

    fn insert(&mut self, node: Node, settings: axle_config::Task) -> usize {
        self.positions.insert(node.clone(), self.nodes.len());
        self.nodes.push(node);
        self.settings.push(settings);
        self.nodes.len() - 1
    }

    fn connect(&mut self, only: bool) -> Result<(), Error> {
        let mut next = 0;
        while next < self.nodes.len() {
            let waits_for = self.depends_on(next, only)?;
            let alongside = self.alongside(next)?;
            self.waits_for.push(waits_for);
            self.with.push(alongside);
            next += 1;
        }
        Ok(())
    }

    fn depends_on(&mut self, place: usize, only: bool) -> Result<Vec<usize>, Error> {
        let Node { package, script } = self.nodes[place].clone();
        let settings = &self.settings[place];
        let entries = match settings.depends_on() {
            Some(entries) => entries.to_vec(),
            None if package.is_some() && kind(&script, settings) == TaskKind::Script => {
                vec![format!("^{script}")]
            }
            None => Vec::new(),
        };
        let mut waits_for = Vec::new();
        for entry in &entries {
            if let Some(wanted) = entry.strip_prefix('^') {
                if !self.exists(wanted) {
                    return Err(self.unknown(place, "dependsOn", entry));
                }
                for found in package.map_or_else(Vec::new, |from| self.nearest(from, wanted, only))
                {
                    let node = Node {
                        package: Some(found),
                        script: wanted.to_owned(),
                    };
                    push_once(&mut waits_for, self.add(node));
                }
            } else if let Some(node) = self.resolve(place, package, "dependsOn", entry)?
                && (!only || self.positions.contains_key(&node))
            {
                push_once(&mut waits_for, self.add(node));
            }
        }
        Ok(waits_for)
    }

    fn alongside(&mut self, place: usize) -> Result<Vec<usize>, Error> {
        let package = self.nodes[place].package;
        let mut alongside = Vec::new();
        for entry in self.settings[place].with().to_vec() {
            if let Some(node) = self.resolve(place, package, "with", &entry)? {
                push_once(&mut alongside, self.add(node));
            }
        }
        Ok(alongside)
    }

    fn exists(&self, script: &str) -> bool {
        self.workspace
            .root_scripts
            .iter()
            .any(|name| name == script)
            || self
                .workspace
                .packages
                .iter()
                .any(|package| has(package, script))
            || self.config.declares(script)
    }

    fn resolve(
        &self,
        place: usize,
        package: Option<usize>,
        key: &'static str,
        entry: &str,
    ) -> Result<Option<Node>, Error> {
        if let Some((name, script)) = entry.split_once('#') {
            return named(self.workspace, name, script)
                .map(Some)
                .map_err(|_| self.unknown(place, key, entry));
        }
        let scripts = package.map_or(&self.workspace.root_scripts, |package| {
            &self.workspace.packages[package].scripts
        });
        if scripts.iter().any(|name| name == entry) {
            return Ok(Some(Node {
                package,
                script: entry.to_owned(),
            }));
        }
        if self.exists(entry) {
            Ok(None)
        } else {
            Err(self.unknown(place, key, entry))
        }
    }

    fn unknown(&self, place: usize, key: &'static str, entry: &str) -> Error {
        let settings = &self.settings[place];
        let from = match key {
            "with" => settings.with.as_ref(),
            _ => settings.depends_on.as_ref(),
        }
        .map_or_else(String::new, |found| found.from.to_string());
        let wanted = entry.trim_start_matches('^');
        let wanted = wanted.split_once('#').map_or(wanted, |(_, script)| script);
        let scripts = self
            .workspace
            .packages
            .iter()
            .flat_map(|package| &package.scripts)
            .chain(&self.workspace.root_scripts);
        Error::UnknownDependency {
            task: self.id(&self.nodes[place]).to_string(),
            key,
            entry: entry.to_owned(),
            from,
            closest: closest::to(wanted, scripts.map(String::as_str)),
        }
    }

    fn check_variant(&self, requested: usize) -> Result<(), Error> {
        let Some(variant) = self.variant else {
            return Ok(());
        };
        if self.settings[..requested]
            .iter()
            .any(|settings| settings.variants.contains_key(variant))
        {
            return Ok(());
        }
        let existing: BTreeSet<&str> = self.settings[..requested]
            .iter()
            .flat_map(|settings| settings.variants.keys().map(String::as_str))
            .collect();
        Err(Error::UnknownVariant {
            variant: variant.to_owned(),
            existing: existing.into_iter().map(str::to_owned).collect(),
        })
    }

    fn check_ready(&self) -> Result<(), Error> {
        for (place, waits_for) in self.waits_for.iter().enumerate() {
            for &dependency in waits_for {
                let settings = &self.settings[dependency];
                let node = &self.nodes[dependency];
                if kind(&node.script, settings) == TaskKind::LongRunning && settings.ready.is_none()
                {
                    return Err(Error::NeverReady {
                        task: self.id(&self.nodes[place]),
                        persistent: self.id(node),
                    });
                }
            }
        }
        Ok(())
    }

    fn check_outputs(&self) -> Result<(), Error> {
        for (place, waits_for) in self.waits_for.iter().enumerate() {
            let wants = self.settings[place]
                .inputs()
                .is_some_and(|inputs| self.config.expand(inputs).outputs);
            if !wants {
                continue;
            }
            for &dependency in waits_for {
                if self.settings[dependency].outputs().is_none() {
                    return Err(Error::OutputsNotDeclared {
                        task: self.id(&self.nodes[place]),
                        dependency: self.id(&self.nodes[dependency]),
                    });
                }
            }
        }
        Ok(())
    }

    fn reach(&self, package: Option<usize>) -> Vec<usize> {
        let Some(package) = package else {
            return Vec::new();
        };
        let mut found: Vec<usize> = filter::reach(&self.dependencies[package], self.dependencies)
            .into_iter()
            .filter(|&reached| reached != package)
            .collect();
        found.sort_unstable();
        found
    }

    fn below<T>(&self, package: usize, wanted: impl Fn(usize) -> Option<T>) -> Vec<T> {
        let mut seen = HashSet::from([package]);
        let mut stack = self.dependencies[package].clone();
        let mut found = Vec::new();
        while let Some(package) = stack.pop() {
            if !seen.insert(package) {
                continue;
            }
            match wanted(package) {
                Some(hit) => found.push(hit),
                None => stack.extend(&self.dependencies[package]),
            }
        }
        found
    }

    fn nearest(&self, package: usize, script: &str, only: bool) -> Vec<usize> {
        self.below(package, |package| {
            let node = Node {
                package: Some(package),
                script: script.to_owned(),
            };
            (has(&self.workspace.packages[package], script)
                && (!only || self.positions.contains_key(&node)))
            .then_some(package)
        })
    }

    fn chosen_below(&self, package: usize) -> Vec<usize> {
        let mut found = self.below(package, |package| {
            let node = Node {
                package: Some(package),
                script: EXEC.to_owned(),
            };
            self.positions.get(&node).copied()
        });
        found.sort_unstable();
        found
    }

    fn folder(&self, node: &Node) -> RelativePath {
        node.package.map_or_else(RelativePath::root, |package| {
            self.workspace.packages[package].path.clone()
        })
    }

    fn id(&self, node: &Node) -> TaskId {
        TaskId {
            package: node
                .package
                .map_or(ROOT, |package| {
                    self.workspace.packages[package].name.as_str()
                })
                .to_owned(),
            script: node.script.clone(),
        }
    }

    fn order(&self) -> Result<Vec<usize>, Error> {
        let mut waiting: Vec<usize> = self.waits_for.iter().map(Vec::len).collect();
        let dependents = dependents(self.waits_for.iter());
        let key = |position: usize| (self.folder(&self.nodes[position]), position);
        let mut ready: BTreeSet<_> = (0..self.nodes.len())
            .filter(|position| waiting[*position] == 0)
            .map(key)
            .collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some((_, position)) = ready.pop_first() {
            order.push(position);
            for dependent in &dependents[position] {
                waiting[*dependent] -= 1;
                if waiting[*dependent] == 0 {
                    ready.insert(key(*dependent));
                }
            }
        }
        if order.len() < self.nodes.len() {
            return Err(self.circle(&waiting));
        }
        Ok(order)
    }

    fn ordered(
        mut self,
        requested: usize,
        mut selector: Option<&mut Selector<'_>>,
        shard: Option<Shard>,
    ) -> Result<Vec<Task>, Error> {
        let order = self.order()?;
        let mut places = vec![0; order.len()];
        for (place, position) in order.iter().enumerate() {
            places[*position] = place;
        }
        let mut settings: Vec<Option<axle_config::Task>> = std::mem::take(&mut self.settings)
            .into_iter()
            .map(Some)
            .collect();
        Ok(order
            .iter()
            .map(|&position| {
                let config = settings[position].take().unwrap_or_default();
                let picked = Picked {
                    requested: position < requested,
                    selector: selector.as_deref_mut(),
                    shard,
                };
                self.task(position, config, picked, &places)
            })
            .collect())
    }

    fn task(
        &self,
        position: usize,
        mut config: axle_config::Task,
        picked: Picked<'_, '_>,
        places: &[usize],
    ) -> Task {
        let node = &self.nodes[position];
        let folder = self.folder(node);
        let reach = self.reach(node.package);
        let inputs = config.inputs().map(|entries| {
            Inputs::new(
                self.workspace,
                &self.config.expand(entries),
                node.package,
                &reach,
            )
        });
        let selection = picked
            .selector
            .filter(|selector| selector.every || config.names_files())
            .map(|selector| {
                selector.select(
                    self.workspace,
                    node.package,
                    &reach,
                    inputs.as_ref(),
                    &config,
                )
            });
        let selection = match picked.shard {
            Some(shard) if picked.requested && config.split() => Some(shard::split(
                shard,
                self.workspace,
                &folder,
                &config,
                selection.as_ref(),
            )),
            _ => selection,
        };
        let selection = selection::apply(&mut config, &folder, selection);
        let moved = |list: &[usize]| {
            let mut moved: Vec<usize> = list.iter().map(|other| places[*other]).collect();
            moved.sort_unstable();
            moved
        };
        Task {
            id: self.id(node),
            folder,
            waits_for: moved(&self.waits_for[position]),
            with: moved(&self.with[position]),
            kind: kind(&node.script, &config),
            requested: picked.requested,
            variant: self
                .variant
                .filter(|variant| config.variants.contains_key(*variant))
                .map(str::to_owned),
            inputs,
            selection,
            config,
        }
    }

    fn circle(&self, waiting: &[usize]) -> Error {
        let mut chain: Vec<usize> = Vec::new();
        let mut position = waiting.iter().position(|count| *count > 0);
        while let Some(current) = position {
            if let Some(start) = chain.iter().position(|seen| *seen == current) {
                chain.drain(..start);
                chain.push(current);
                break;
            }
            chain.push(current);
            position = self.waits_for[current]
                .iter()
                .copied()
                .find(|dependency| waiting[*dependency] > 0);
        }
        Error::Circle {
            chain: chain
                .into_iter()
                .map(|position| self.id(&self.nodes[position]))
                .collect(),
        }
    }
}

#[must_use]
pub fn dependents<'a>(waits_for: impl ExactSizeIterator<Item = &'a Vec<usize>>) -> Vec<Vec<usize>> {
    let mut dependents = vec![Vec::new(); waits_for.len()];
    for (position, dependencies) in waits_for.enumerate() {
        for &dependency in dependencies {
            dependents[dependency].push(position);
        }
    }
    dependents
}
