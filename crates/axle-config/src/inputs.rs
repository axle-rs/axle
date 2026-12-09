use std::collections::{BTreeMap, BTreeSet};

use crate::error::INPUT;
use crate::file::{Located, ProjectFile, RootFile, TaskFile};
use crate::merge::{Layer, SPREAD};
use crate::{Config, Error, FROM_ROOT, Input};

const DEFAULT: &str = "default";
const EVERYTHING: &str = "**/*";
const OUTPUTS: &str = "outputs";

type Entries = Located<Vec<Located<Input>>>;
type Sets<'a> = BTreeMap<&'a str, Vec<(&'a Layer<RootFile>, &'a Entries)>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Project,
    Root,
    Dependencies,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    pub scope: Scope,
    pub glob: String,
    pub exclude: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expanded {
    pub patterns: Vec<Pattern>,
    pub commands: Vec<String>,
    pub outputs: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Task,
    Set,
    Global,
}

impl Config {
    #[must_use]
    pub fn expand(&self, entries: &[Input]) -> Expanded {
        let mut expanded = Expanded::default();
        for entry in entries {
            self.add(entry, Scope::Project, &mut expanded, &mut Vec::new());
        }
        expanded
    }

    #[must_use]
    pub fn global_patterns(&self) -> Option<Vec<Pattern>> {
        let found = self.global_inputs.as_ref()?;
        Some(
            found
                .value
                .iter()
                .map(|entry| pattern(entry, Scope::Root))
                .collect(),
        )
    }

    fn names_set(&self, name: &str) -> bool {
        name == DEFAULT || self.inputs.contains_key(name)
    }

    fn add(&self, entry: &Input, scope: Scope, into: &mut Expanded, seen: &mut Vec<String>) {
        let entry = match entry {
            Input::Glob(glob) => glob,
            Input::Command(command) => {
                if !into.commands.contains(command) {
                    into.commands.push(command.clone());
                }
                return;
            }
        };
        if let Some(name) = entry.strip_prefix('^') {
            if name == OUTPUTS {
                into.outputs = true;
            } else {
                self.add_set(name, Scope::Dependencies, into, seen);
            }
            return;
        }
        if !entry.starts_with('!') && self.names_set(entry) {
            self.add_set(entry, scope, into, seen);
            return;
        }
        into.patterns.push(pattern(entry, scope));
    }

    fn add_set(&self, name: &str, scope: Scope, into: &mut Expanded, seen: &mut Vec<String>) {
        if seen.iter().any(|done| done == name) {
            return;
        }
        seen.push(name.to_owned());
        match self.inputs.get(name) {
            Some(found) => {
                for entry in &found.value {
                    self.add(entry, scope, into, seen);
                }
            }
            None if name == DEFAULT => into.patterns.push(pattern(EVERYTHING, scope)),
            None => {}
        }
        seen.pop();
    }
}

fn pattern(entry: &str, scope: Scope) -> Pattern {
    let (exclude, glob) = entry
        .strip_prefix('!')
        .map_or((false, entry), |glob| (true, glob));
    let (scope, glob) = glob
        .strip_prefix(FROM_ROOT)
        .map_or((scope, glob), |glob| (Scope::Root, glob));
    Pattern {
        scope,
        glob: glob.to_owned(),
        exclude,
    }
}

fn sets(root: &[Layer<RootFile>]) -> Sets<'_> {
    let mut sets: Sets<'_> = BTreeMap::new();
    for layer in root {
        for (name, entries) in &layer.file.inputs {
            sets.entry(name).or_default().push((layer, entries));
        }
    }
    sets
}

fn names<'a>(sets: &Sets<'a>) -> BTreeSet<&'a str> {
    sets.keys().copied().chain([DEFAULT]).collect()
}

pub(crate) fn check_file(root: &[Layer<RootFile>], file: &Layer<ProjectFile>) -> Result<(), Error> {
    project_inputs(file, &names(&sets(root)))
}

fn project_inputs(layer: &Layer<ProjectFile>, names: &BTreeSet<&str>) -> Result<(), Error> {
    for task in layer.file.tasks.values() {
        task_inputs(layer, task, names)?;
    }
    Ok(())
}

pub(crate) fn check(root: &[Layer<RootFile>], files: &[&Layer<ProjectFile>]) -> Result<(), Error> {
    let sets = sets(root);
    let names = names(&sets);
    for layer in root {
        for entries in layer.file.inputs.values() {
            inputs_of(layer, entries.value(), &names, Place::Set)?;
        }
        if let Some(global) = &layer.file.global_inputs {
            for found in global.value() {
                entry_of(layer, found, found.value(), &names, Place::Global)?;
            }
        }
        for task in layer.file.tasks.values() {
            task_inputs(layer, task, &names)?;
        }
    }
    for layer in files {
        project_inputs(layer, &names)?;
    }
    for name in sets.keys() {
        circle(name, &sets, &mut Vec::new())?;
    }
    Ok(())
}

fn task_inputs<F>(layer: &Layer<F>, task: &TaskFile, names: &BTreeSet<&str>) -> Result<(), Error> {
    if let Some(inputs) = &task.inputs {
        inputs_of(layer, inputs.value(), names, Place::Task)?;
    }
    for variant in task.variants.values() {
        task_inputs(layer, variant.value(), names)?;
    }
    Ok(())
}

fn inputs_of<F>(
    layer: &Layer<F>,
    entries: &[Located<Input>],
    names: &BTreeSet<&str>,
    place: Place,
) -> Result<(), Error> {
    for found in entries {
        match found.value() {
            Input::Glob(entry) => entry_of(layer, found, entry, names, place)?,
            Input::Command(command) if command.trim().is_empty() => {
                return Err(layer.mistake(found, "the command of an input can't be empty"));
            }
            Input::Command(_) => {}
        }
    }
    Ok(())
}

fn entry_of<F, T>(
    layer: &Layer<F>,
    found: &Located<T>,
    entry: &str,
    names: &BTreeSet<&str>,
    place: Place,
) -> Result<(), Error> {
    if let Some(name) = entry.strip_prefix('^') {
        return match place {
            Place::Task if name == OUTPUTS || names.contains(name) => Ok(()),
            Place::Task => {
                let known: Vec<&str> = names.iter().copied().collect();
                Err(layer.mistake(
                    found,
                    &format!(
                        "{entry} names no input set; the sets are {}",
                        known.join(", ")
                    ),
                ))
            }
            Place::Set | Place::Global => Err(layer.mistake(
                found,
                "an entry starting with ^ only goes in a task's inputs",
            )),
        };
    }
    if entry.starts_with("!^") {
        return Err(layer.mistake(found, "! can't leave out an entry starting with ^"));
    }
    if place != Place::Global && names.contains(entry) {
        return Ok(());
    }
    let glob = entry.strip_prefix('!').unwrap_or(entry);
    layer.glob(
        found,
        entry,
        glob.strip_prefix(FROM_ROOT).unwrap_or(glob),
        INPUT,
    )
}

fn circle<'a>(name: &'a str, sets: &Sets<'a>, chain: &mut Vec<&'a str>) -> Result<(), Error> {
    let Some(layers) = sets.get(name) else {
        return Ok(());
    };
    chain.push(name);
    walk(layers, layers.len(), sets, chain)?;
    chain.pop();
    Ok(())
}

fn walk<'a>(
    layers: &[(&'a Layer<RootFile>, &'a Entries)],
    above: usize,
    sets: &Sets<'a>,
    chain: &mut Vec<&'a str>,
) -> Result<(), Error> {
    let Some(&(layer, entries)) = above.checked_sub(1).and_then(|at| layers.get(at)) else {
        return Ok(());
    };
    for found in entries.value() {
        let Input::Glob(entry) = found.value() else {
            continue;
        };
        let entry = entry.as_str();
        if entry == SPREAD {
            walk(layers, above - 1, sets, chain)?;
            continue;
        }
        if chain.contains(&entry) {
            chain.push(entry);
            return Err(layer.mistake(
                found,
                &format!(
                    "input sets include each other in a circle: {}",
                    chain.join(" → ")
                ),
            ));
        }
        if sets.contains_key(entry) {
            circle(entry, sets, chain)?;
        }
    }
    Ok(())
}
