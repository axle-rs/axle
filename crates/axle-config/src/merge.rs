use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use axle_paths::RelativePath;
use axle_repository::closest;
use globset::Glob;
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::file::{
    Located, ProjectFile, ReadyFile, ReleaseGroupFile, RootFile, RuleFile, Strings, TaskFile,
};
use crate::{
    Boundaries, CHANGED_FILES, Cache, Check, Ci, Config, Contributed, Error, FILE, FROM_ROOT,
    FileKind, GeneratorEntry, Hooks, Input, PluginEntry, Pool, Project, Proxy, READY_TIMEOUT,
    Ready, Release, ReleaseGroup, Remote, Rule, Run, Source, Sourced, Sync, TEST_FILES, Task,
    Watch, inputs, projects,
};

pub(crate) const SPREAD: &str = "...";

trait Entry: Clone {
    fn spread(&self) -> bool;
}

impl Entry for String {
    fn spread(&self) -> bool {
        self == SPREAD
    }
}

impl Entry for Input {
    fn spread(&self) -> bool {
        matches!(self, Self::Glob(glob) if glob == SPREAD)
    }
}

#[derive(Debug)]
pub(crate) struct Layer<F> {
    pub(crate) path: String,
    text: String,
    pub(crate) file: F,
    plugin: Option<String>,
}

trait Tasks {
    fn tasks(&self) -> &BTreeMap<String, TaskFile>;
}

impl Tasks for RootFile {
    fn tasks(&self) -> &BTreeMap<String, TaskFile> {
        &self.tasks
    }
}

impl Tasks for ProjectFile {
    fn tasks(&self) -> &BTreeMap<String, TaskFile> {
        &self.tasks
    }
}

trait Origin {
    fn source(&self, start: usize) -> Source;
}

impl<F> Origin for Layer<F> {
    fn source(&self, start: usize) -> Source {
        match &self.plugin {
            Some(plugin) => Source::Plugin(plugin.clone()),
            None => Source::File {
                path: self.path.clone(),
                line: position(&self.text, start).0,
            },
        }
    }
}

impl<F> Layer<F> {
    fn at<T>(&self, located: &Located<T>) -> Source {
        self.source(located.start())
    }

    pub(crate) fn mistake<T>(&self, located: &Located<T>, reason: &str) -> Error {
        self.mistake_at(located.start(), reason)
    }

    fn mistake_at(&self, start: usize, reason: &str) -> Error {
        let (line, column) = position(&self.text, start);
        Error::Parse {
            file: self.path.clone(),
            line,
            column,
            reason: reason.to_owned(),
        }
    }

    fn problem(&self, reason: &str) -> Error {
        Error::Parse {
            file: self.path.clone(),
            line: 0,
            column: 0,
            reason: reason.to_owned(),
        }
    }

    pub(crate) fn glob<T>(
        &self,
        located: &Located<T>,
        written: &str,
        glob: &str,
        key: &'static str,
    ) -> Result<(), Error> {
        Glob::new(glob).map(drop).map_err(|error| {
            let (line, column) = position(&self.text, located.start());
            Error::InvalidGlob {
                key,
                file: self.path.clone(),
                line,
                column,
                pattern: written.to_owned(),
                reason: error.kind().to_string(),
            }
        })
    }

    pub(crate) fn strings(&self, get: impl Fn(&F) -> &Strings) -> Option<Sourced<Vec<String>>> {
        get(&self.file)
            .as_ref()
            .map(|found| Sourced::new(found.value().clone(), self.at(found)))
    }
}

pub(crate) fn read_root(root: &Path) -> Result<Vec<Layer<RootFile>>, Error> {
    let mut layers = Vec::new();
    if let Some(file) = load::<RootFile>(&root.join(FILE), FILE)? {
        outdated(&file)?;
        let mut chain = vec![FILE.to_owned()];
        presets(root, &file, &root.join(FILE), &mut chain, &mut layers)?;
        layers.push(file);
    }
    Ok(layers)
}

pub(crate) fn read_ci(root: &Path) -> Result<Option<Ci>, Error> {
    Ok(load::<RootFile>(&root.join(FILE), FILE)?
        .and_then(|layer| layer.file.ci)
        .map(|ci| Ci {
            setup: ci.setup.filter(|setup| !setup.trim().is_empty()),
            prepare: ci.prepare,
            env: ci.env,
            silence: ci.silence.map(|silence| silence.0),
            size: ci.size,
            image: ci.image,
            tasks: ci.tasks,
            after: ci.after,
            machines: ci.machines.unwrap_or(1),
            branches: ci.branches,
            pull_requests: ci.pull_requests.unwrap_or(true),
            pools: ci
                .pools
                .into_iter()
                .map(|(name, pool)| Pool {
                    name,
                    machines: pool.machines.unwrap_or(1),
                    size: pool.size,
                    image: pool.image,
                    tasks: pool.tasks,
                })
                .collect(),
        }))
}

fn outdated(layer: &Layer<RootFile>) -> Result<(), Error> {
    for (found, old, new) in [
        (&layer.file.old_env, "env", "globalEnv"),
        (
            &layer.file.old_pass_through_env,
            "passThroughEnv",
            "globalPassThroughEnv",
        ),
    ] {
        if let Some(found) = found {
            let (line, column) = position(&layer.text, found.start());
            return Err(Error::Outdated {
                file: layer.path.clone(),
                line,
                column,
                old,
                new,
            });
        }
    }
    Ok(())
}

pub(crate) fn read_projects(
    root: &Path,
    layers: Vec<Layer<RootFile>>,
    packages: &[&str],
) -> Result<Config, Error> {
    let packages: Vec<&str> = packages
        .iter()
        .copied()
        .filter(|folder| *folder != ".")
        .collect();
    let found = projects::find(root, layers.last(), &packages)?;
    let folders: Vec<(&str, bool)> = packages
        .iter()
        .map(|folder| (*folder, false))
        .chain(found.folders.iter().map(|folder| (folder.as_str(), true)))
        .collect();
    let files = files(root, &folders)?;
    inputs::check(&layers, &files.values().collect::<Vec<_>>())?;
    let mut config = settings(root, layers, files);
    config.warnings = found.warnings;
    for folder in &found.folders {
        let Some(layer) = config.files.get(folder.as_str()) else {
            continue;
        };
        let name = layer
            .file
            .name
            .as_ref()
            .map_or_default(|name| name.value().clone());
        let tasks: Vec<String> = layer.file.tasks.keys().cloned().collect();
        for task in &tasks {
            if config.task(folder, task, None).command.is_none() {
                return Err(layer.problem(&format!(
                    "the task {task} has no command, and a project's tasks need one"
                )));
            }
        }
        config.projects.push(Project {
            name,
            folder: folder.clone(),
            tasks,
        });
    }
    Ok(config)
}

fn files(
    root: &Path,
    folders: &[(&str, bool)],
) -> Result<HashMap<String, Layer<ProjectFile>>, Error> {
    folders
        .par_iter()
        .map(|(folder, project)| {
            let shown = format!("{folder}/{FILE}");
            let Some(file) = load(&root.join(folder).join(FILE), &shown)? else {
                return Ok(None);
            };
            named(&file, *project)?;
            Ok(Some(((*folder).to_owned(), file)))
        })
        .filter_map(Result::transpose)
        .collect()
}

fn named(layer: &Layer<ProjectFile>, project: bool) -> Result<(), Error> {
    match (&layer.file.name, project) {
        (Some(_), true) | (None, false) => Ok(()),
        (None, true) => Err(layer.problem(&format!(
            "a project listed under projects in {FILE} needs a name"
        ))),
        (Some(name), false) => Err(layer.mistake(
            name,
            "name only goes in a project listed under projects at the root; a package's name comes from its package.json",
        )),
    }
}

fn load<F: DeserializeOwned + Tasks>(path: &Path, shown: &str) -> Result<Option<Layer<F>>, Error> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(Error::Read {
                file: shown.to_owned(),
                reason: error.to_string(),
            });
        }
    };
    parse(text, shown).map(Some)
}

fn parse<F: DeserializeOwned + Tasks>(text: String, shown: &str) -> Result<Layer<F>, Error> {
    let file: F = toml::from_str(&text).map_err(|error| {
        let (line, column) = error
            .span()
            .map_or((0, 0), |span| position(&text, span.start));
        Error::Parse {
            file: shown.to_owned(),
            line,
            column,
            reason: unknown_key(error.message().trim()),
        }
    })?;
    let layer = Layer {
        path: shown.to_owned(),
        text,
        file,
        plugin: None,
    };
    for task in layer.file.tasks().values() {
        check(&layer, task, false)?;
    }
    Ok(layer)
}

pub(crate) fn check_text(
    root: &Path,
    shown: &str,
    text: &str,
    kind: FileKind,
) -> Result<(), Error> {
    if kind == FileKind::Root {
        let layer = parse::<RootFile>(text.to_owned(), shown)?;
        outdated(&layer)?;
        let mut layers = Vec::new();
        presets(
            root,
            &layer,
            &root.join(FILE),
            &mut vec![FILE.to_owned()],
            &mut layers,
        )?;
        layers.push(layer);
        return inputs::check(&layers, &[]);
    }
    let layer = parse::<ProjectFile>(text.to_owned(), shown)?;
    if kind != FileKind::Other {
        named(&layer, kind == FileKind::Project)?;
    }
    match read_root(root) {
        Ok(layers) => inputs::check(&layers, &[&layer]),
        Err(_) => Ok(()),
    }
}

pub(crate) fn preset(root: &Path, file: &Path, name: &str) -> Option<PathBuf> {
    if name.starts_with('.') || Path::new(name).is_absolute() {
        let found = file.parent().unwrap_or(root).join(name);
        return Some(axle_paths::absolute(&found).unwrap_or(found));
    }
    root.ancestors()
        .map(|folder| folder.join("node_modules").join(name))
        .find(|folder| folder.is_dir())
        .map(|folder| linked(root, folder.join(FILE)))
}

fn linked(root: &Path, file: PathBuf) -> PathBuf {
    let (Ok(real), Ok(base)) = (fs::canonicalize(&file), fs::canonicalize(root)) else {
        return file;
    };
    match real.strip_prefix(&base) {
        Ok(inside)
            if !inside
                .components()
                .any(|part| part.as_os_str() == "node_modules") =>
        {
            root.join(inside)
        }
        _ => file,
    }
}

fn check<F>(layer: &Layer<F>, task: &TaskFile, variant: bool) -> Result<(), Error> {
    check_globs(layer, task)?;
    check_placeholders(layer, task)?;
    check_ready(layer, task)?;
    if variant && let Some(description) = &task.description {
        return Err(layer.mistake(
            description,
            "a variant can't have a description of its own; it keeps its task's",
        ));
    }
    for found in task.variants.values() {
        if variant {
            return Err(layer.mistake(found, "a variant can't have variants of its own"));
        }
        check(layer, found.value(), true)?;
    }
    Ok(())
}

fn check_globs<F>(layer: &Layer<F>, task: &TaskFile) -> Result<(), Error> {
    for glob in task.outputs.iter().flat_map(Located::value) {
        let pattern = glob.value();
        let pattern = pattern.strip_prefix('!').unwrap_or(pattern);
        layer.glob(
            glob,
            glob.value(),
            pattern.strip_prefix(FROM_ROOT).unwrap_or(pattern),
            "output",
        )?;
    }
    for glob in task.test_files.iter().flat_map(Located::value) {
        let pattern = glob.value();
        layer.glob(
            glob,
            pattern,
            pattern.strip_prefix('!').unwrap_or(pattern),
            "test file",
        )?;
    }
    Ok(())
}

fn check_placeholders<F>(layer: &Layer<F>, task: &TaskFile) -> Result<(), Error> {
    if let Some(arguments) = &task.arguments
        && let Some(placeholder) = arguments.value().iter().find_map(|argument| {
            [CHANGED_FILES, TEST_FILES]
                .into_iter()
                .find(|placeholder| argument != placeholder && argument.contains(placeholder))
        })
    {
        return Err(layer.mistake(
            arguments,
            &format!(
                "{placeholder} has to be an argument of its own, since it stands for a list of files"
            ),
        ));
    }
    if let Some(fallback) = &task.fallback_arguments
        && let Some(placeholder) = [CHANGED_FILES, TEST_FILES].into_iter().find(|placeholder| {
            fallback
                .value()
                .iter()
                .any(|argument| argument.contains(placeholder))
        })
    {
        return Err(layer.mistake(
            fallback,
            &format!(
                "fallbackArguments can't use {placeholder}, since they're for when Axle can't name the files"
            ),
        ));
    }
    Ok(())
}

fn check_ready<F>(layer: &Layer<F>, task: &TaskFile) -> Result<(), Error> {
    let Some(ready) = &task.ready else {
        return Ok(());
    };
    let ReadyFile { port, url, log, .. } = ready.value();
    let kinds =
        usize::from(port.is_some()) + usize::from(url.is_some()) + usize::from(log.is_some());
    if kinds > 1 {
        return Err(layer.mistake(ready, "ready takes one of port, url or log, not several"));
    }
    match url {
        Some(url) if !url.value().starts_with("http://") => {
            Err(layer.mistake(url, "a ready url has to start with http://"))
        }
        _ => Ok(()),
    }
}

fn only_at_the_root(preset: &Layer<RootFile>) -> Result<(), Error> {
    let file = &preset.file;
    for (key, start) in [
        ("projects", file.projects.as_ref().map(Located::start)),
        ("generators", file.generators.as_ref().map(Located::start)),
        ("plugins", file.plugins.as_ref().map(Located::start)),
    ] {
        if let Some(start) = start {
            return Err(preset.mistake_at(
                start,
                &format!(
                    "{key} can only be listed in the repository's own axle.toml, not in a preset"
                ),
            ));
        }
    }
    Ok(())
}

fn presets(
    root: &Path,
    layer: &Layer<RootFile>,
    path: &Path,
    chain: &mut Vec<String>,
    out: &mut Vec<Layer<RootFile>>,
) -> Result<(), Error> {
    for entry in &layer.file.extends {
        let name = entry.value();
        let found = preset(root, path, name).ok_or_else(|| Error::MissingPreset {
            name: name.clone(),
            file: layer.path.clone(),
            line: position(&layer.text, entry.start()).0,
        })?;
        let found = axle_paths::absolute(&found).unwrap_or(found);
        let shown = found.strip_prefix(root).map_or_else(
            |_| found.display().to_string(),
            |inside| RelativePath::new(inside).as_str().to_owned(),
        );
        if chain.contains(&shown) {
            chain.push(shown);
            return Err(Error::PresetLoop {
                chain: std::mem::take(chain),
            });
        }
        let preset = load::<RootFile>(&found, &shown)?.ok_or_else(|| Error::Read {
            file: shown.clone(),
            reason: "the file doesn't exist".to_owned(),
        })?;
        outdated(&preset)?;
        only_at_the_root(&preset)?;
        chain.push(shown);
        presets(root, &preset, &found, chain, out)?;
        chain.pop();
        out.push(preset);
    }
    Ok(())
}

fn rules(found: Option<Sourced<Vec<RuleFile>>>) -> Vec<Rule> {
    found.map_or_else(Vec::new, |found| {
        found
            .value
            .into_iter()
            .map(|rule| Rule {
                tag: rule.tag,
                allow: rule.allow,
                deny: rule.deny,
            })
            .collect()
    })
}

fn groups(found: Option<Sourced<Vec<ReleaseGroupFile>>>) -> Vec<ReleaseGroup> {
    found.map_or_else(Vec::new, |found| {
        found
            .value
            .into_iter()
            .map(|group| ReleaseGroup {
                name: group.name,
                packages: group.packages,
                mode: group.mode,
                versions: group.versions,
                tag: group.tag,
                changelog: group.changelog,
                also_update: group.also_update,
            })
            .collect()
    })
}

fn rooted(root: &Path, found: Option<Sourced<String>>) -> Option<Sourced<PathBuf>> {
    found.map(|found| Sourced {
        value: root.join(&found.value),
        from: found.from,
        adds_to: found.adds_to,
    })
}

pub(crate) fn settings(
    root: &Path,
    layers: Vec<Layer<RootFile>>,
    files: HashMap<String, Layer<ProjectFile>>,
) -> Config {
    macro_rules! pick {
        ($how:ident, $($section:ident).+) => {
            $how(layers.iter().filter_map(|layer| {
                layer.file.$($section).+.as_ref().map(|found| (found.value().clone(), layer.at(found)))
            }))
        };
    }
    Config {
        global_env: values(pick!(list, global_env)),
        global_pass_through_env: values(pick!(list, global_pass_through_env)),
        framework_env: pick!(last, framework_env).is_none_or(|found| found.value),
        inputs: sets(&layers),
        global_inputs: list(layers.iter().filter_map(|layer| {
            layer
                .file
                .global_inputs
                .as_ref()
                .map(|found| (globs(found), layer.at(found)))
        })),
        affected: pick!(last, affected),
        base: pick!(last, base),
        projects: Vec::new(),
        plugins: plugins(&layers),
        generators: generators(root, &layers),
        sync: Sync {
            typescript_references: pick!(last, sync.typescript_references)
                .is_some_and(|found| found.value),
        },
        boundaries: Boundaries {
            rules: rules(pick!(last, boundaries.rules)),
            undeclared_imports: pick!(last, boundaries.undeclared_imports)
                .is_none_or(|found| found.value),
            ignore_imports: values(pick!(list, boundaries.ignore_imports)),
        },
        release: Release {
            mode: pick!(last, release.mode).map_or_default(|found| found.value),
            versions: pick!(last, release.versions).map_or_default(|found| found.value),
            changelog: pick!(last, release.changelog).is_none_or(|found| found.value),
            hosting: pick!(last, release.hosting).map(|found| found.value),
            also_update: values(pick!(list, release.also_update)),
            tag: pick!(last, release.tag).map(|found| found.value),
            groups: groups(pick!(last, release.groups)),
        },
        scan_imports: pick!(last, scan_imports).is_some_and(|found| found.value),
        run: Run {
            concurrency: pick!(last, run.concurrency),
            r#continue: pick!(last, run.r#continue),
            log_order: pick!(last, run.log_order),
            output_logs: pick!(last, run.output_logs),
            env_mode: pick!(last, run.env_mode),
            check_inputs: pick!(last, run.check_inputs),
            check_inputs_with: pick!(last, run.check_inputs_with),
            ui: pick!(last, run.ui),
            log_file: rooted(root, pick!(last, run.log_file)),
        },
        cache: Cache {
            mode: pick!(last, cache.mode),
            dir: rooted(root, pick!(last, cache.dir)),
            max_age: pick!(last, cache.max_age),
            max_size: pick!(last, cache.max_size),
            remote: Remote {
                url: pick!(last, cache.remote.url).map(|found| Sourced {
                    value: if found.value.contains("://") {
                        found.value
                    } else {
                        root.join(&found.value).display().to_string()
                    },
                    from: found.from,
                    adds_to: found.adds_to,
                }),
                team: pick!(last, cache.remote.team),
                signature: pick!(last, cache.remote.signature),
                encryption: pick!(last, cache.remote.encryption),
                reports: pick!(last, cache.remote.reports),
                logs: pick!(last, cache.remote.logs),
                timeout: pick!(last, cache.remote.timeout),
            },
        },
        hooks: Hooks {
            before: values(pick!(list, hooks.before)),
            after: values(pick!(list, hooks.after)),
        },
        watch: Watch {
            ignore: values(pick!(list, watch.ignore)),
        },
        proxy: Proxy {
            port: pick!(last, proxy.port),
            routes: pick!(last, proxy.routes).map_or_default(|found| found.value.0),
        },
        warnings: Vec::new(),
        root: layers,
        files,
        plugged: HashMap::new(),
    }
}

fn generators(root: &Path, layers: &[Layer<RootFile>]) -> Vec<GeneratorEntry> {
    layers.last().map_or_else(Vec::new, |layer| {
        layer
            .file
            .generators
            .iter()
            .flat_map(Located::value)
            .map(|(name, generator)| GeneratorEntry {
                name: name.clone(),
                folder: root.join(&generator.path),
            })
            .collect()
    })
}

pub(crate) fn plugins(layers: &[Layer<RootFile>]) -> Vec<PluginEntry> {
    layers
        .last()
        .and_then(|layer| layer.file.plugins.as_ref())
        .map_or_else(Vec::new, |plugins| {
            plugins
                .value()
                .iter()
                .map(|(name, plugin)| PluginEntry {
                    name: name.clone(),
                    source: plugin.source.clone(),
                    hash: plugin.hash.clone(),
                    timeout: plugin.timeout,
                    settings: plugin.settings.clone(),
                    capabilities: Vec::new(),
                })
                .collect()
        })
}

pub(crate) fn contributed(
    task: Contributed,
    root: &[Layer<RootFile>],
) -> Result<Layer<ProjectFile>, Error> {
    let Contributed {
        plugin,
        project,
        name,
        command,
        mut settings,
        ..
    } = task;
    let failed = |reason: String| Error::Plugin {
        plugin: plugin.clone(),
        project: project.clone(),
        task: name.clone(),
        reason,
    };
    settings.insert("command".to_owned(), Value::String(command));
    let mut tasks = Map::new();
    tasks.insert(name.clone(), Value::Object(settings));
    let mut file = Map::new();
    file.insert("tasks".to_owned(), Value::Object(tasks));
    let text = toml::to_string(&file).map_err(|error| failed(error.to_string()))?;
    let mut layer = parse::<ProjectFile>(text, &format!("plugin {plugin}"))
        .and_then(|layer| inputs::check_file(root, &layer).map(|()| layer))
        .map_err(|error| {
            failed(match error {
                Error::Parse { reason, .. } => reason,
                Error::InvalidGlob {
                    key,
                    pattern,
                    reason,
                    ..
                } => format!("the {key} \"{pattern}\" isn't a valid pattern: {reason}"),
                other => other.to_string(),
            })
        })?;
    layer.plugin = Some(plugin);
    Ok(layer)
}

pub(crate) fn task(
    plugged: &[Layer<ProjectFile>],
    root: &[Layer<RootFile>],
    project: Option<&Layer<ProjectFile>>,
    script: &str,
    variant: Option<&str>,
) -> Task {
    let mut found: Vec<(&dyn Origin, &TaskFile)> = Vec::new();
    for layer in plugged {
        if let Some(task) = layer.file.tasks.get(script) {
            found.push((layer, task));
        }
    }
    for layer in root {
        if let Some(task) = layer.file.tasks.get(script) {
            found.push((layer, task));
        }
    }
    if let Some(layer) = project
        && let Some(task) = layer.file.tasks.get(script)
    {
        found.push((layer, task));
    }
    let base = found.len();
    if let Some(variant) = variant {
        for place in 0..base {
            let (layer, task) = found[place];
            if let Some(chosen) = task.variants.get(variant) {
                found.push((layer, chosen.value()));
            }
        }
    }
    merged(&found, &found[..base])
}

fn merged(found: &[(&dyn Origin, &TaskFile)], base: &[(&dyn Origin, &TaskFile)]) -> Task {
    macro_rules! merge {
        ($how:ident, $key:ident) => {
            $how(found.iter().filter_map(|(layer, task)| {
                task.$key
                    .as_ref()
                    .map(|value| (value.value().clone(), layer.source(value.start())))
            }))
        };
    }
    macro_rules! globs {
        ($key:ident) => {
            list(found.iter().filter_map(|(layer, task)| {
                task.$key
                    .as_ref()
                    .map(|found| (globs(found), layer.source(found.start())))
            }))
        };
    }
    let mut set_env = BTreeMap::new();
    for (layer, task) in found {
        for (name, value) in &task.set_env {
            set_env.insert(
                name.clone(),
                Sourced::new(value.value().clone(), layer.source(value.start())),
            );
        }
    }
    let readies: Vec<(&dyn Origin, &ReadyFile)> = found
        .iter()
        .filter_map(|(layer, task)| task.ready.as_ref().map(|ready| (*layer, ready.value())))
        .collect();
    let check = last(readies.iter().filter_map(|(layer, ready)| {
        let (check, start) = match ready {
            ReadyFile {
                port: Some(port), ..
            } => (Check::Port(*port.value()), port.start()),
            ReadyFile { url: Some(url), .. } => (Check::Url(url.value().clone()), url.start()),
            ReadyFile { log: Some(log), .. } => (Check::Log(log.value().clone()), log.start()),
            _ => return None,
        };
        Some((check, layer.source(start)))
    }));
    let timeout = last(readies.iter().filter_map(|(layer, ready)| {
        ready
            .timeout
            .as_ref()
            .map(|timeout| (*timeout.value(), layer.source(timeout.start())))
    }))
    .unwrap_or_else(|| Sourced::new(READY_TIMEOUT, Source::Default));
    let mut variants = BTreeMap::new();
    for (layer, task) in base {
        for (name, variant) in &task.variants {
            variants.insert(name.clone(), layer.source(variant.start()));
        }
    }
    Task {
        description: last(base.iter().filter_map(|(layer, task)| {
            task.description
                .as_ref()
                .map(|value| (value.value().clone(), layer.source(value.start())))
        })),
        command: merge!(last, command),
        arguments: merge!(list, arguments),
        fallback_arguments: merge!(list, fallback_arguments),
        depends_on: merge!(list, depends_on),
        outputs: globs!(outputs),
        inputs: globs!(inputs),
        test_files: globs!(test_files),
        env: merge!(list, env),
        pass_through_env: merge!(list, pass_through_env),
        set_env,
        cache: merge!(last, cache),
        persistent: merge!(last, persistent),
        with: merge!(list, with),
        ready: check.map(|check| Ready { check, timeout }),
        exclusive: merge!(last, exclusive),
        interactive: merge!(last, interactive),
        batch: merge!(last, batch),
        restart: merge!(last, restart),
        retries: merge!(last, retries),
        split: merge!(last, split),
        timeout: merge!(last, timeout),
        variants,
    }
}

fn globs<T: Clone>(found: &Located<Vec<Located<T>>>) -> Vec<T> {
    found
        .value()
        .iter()
        .map(|glob| glob.value().clone())
        .collect()
}

fn values(found: Option<Sourced<Vec<String>>>) -> Vec<String> {
    found.map_or_else(Vec::new, |found| found.value)
}

fn last<T>(found: impl Iterator<Item = (T, Source)>) -> Option<Sourced<T>> {
    found.last().map(|(value, from)| Sourced::new(value, from))
}

fn list<T: Entry>(found: impl Iterator<Item = (Vec<T>, Source)>) -> Option<Sourced<Vec<T>>> {
    let mut merged: Option<Sourced<Vec<T>>> = None;
    for (value, from) in found {
        if !value.iter().any(Entry::spread) {
            merged = Some(Sourced::new(value, from));
            continue;
        }
        let weaker = merged.take();
        let mut adds_to = Vec::new();
        let mut entries = Vec::new();
        for entry in value {
            if !entry.spread() {
                entries.push(entry);
            } else if let Some(weaker) = &weaker {
                entries.extend(weaker.value.iter().cloned());
            }
        }
        if let Some(weaker) = weaker {
            adds_to.push(weaker.from);
            adds_to.extend(weaker.adds_to);
        }
        merged = Some(Sourced {
            value: entries,
            from,
            adds_to,
        });
    }
    merged
}

fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rfind('\n').map_or(before, |end| &before[end + 1..]);
    (line, column.chars().count() + 1)
}

fn sets(layers: &[Layer<RootFile>]) -> BTreeMap<String, Sourced<Vec<Input>>> {
    let names: BTreeSet<&String> = layers
        .iter()
        .flat_map(|layer| layer.file.inputs.keys())
        .collect();
    names
        .into_iter()
        .filter_map(|name| {
            let found = list(layers.iter().filter_map(|layer| {
                layer
                    .file
                    .inputs
                    .get(name)
                    .map(|entries| (globs(entries), layer.at(entries)))
            }))?;
            Some((name.clone(), found))
        })
        .collect()
}

fn unknown_key(reason: &str) -> String {
    let Some((unknown, expected)) = reason
        .strip_prefix("unknown field `")
        .and_then(|rest| rest.split_once("`, expected one of "))
    else {
        return reason.to_owned();
    };
    let keys: Vec<&str> = expected
        .split(", ")
        .map(|key| key.trim_matches('`'))
        .collect();
    closest::to(unknown, keys.into_iter()).map_or_else(
        || reason.to_owned(),
        |meant| format!("unknown field `{unknown}`, did you mean `{meant}`?"),
    )
}
