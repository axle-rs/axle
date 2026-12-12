use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use axle_config::Config;
use axle_engine::app::{self, Framework, Kind, Starter};
use axle_engine::edits::{self, Change};
use axle_engine::generate::{self, Chosen, Listed, NAME, Origin, Planned};
use axle_engine::relocate;
use axle_engine::tooling::Shared;
use axle_engine::{Failed, add, catalog, finish};
use axle_generate::{Choices, Creates, Error, Generator, Kind as VariableKind, NO, Variable, YES};
use axle_repository::{PackageManager, Workspace};
use axle_ui::ask::Choice;
use axle_ui::{BOLD, DIM};
use serde_json::{Value, json};

use crate::arguments::GenerateOptions;
use crate::output::{self, NOT_WRITTEN};
use crate::page::Page;
use crate::repository::{self, Plugins};

const FORM: Page = Page {
    html: include_str!("../../../form/src/page.html"),
    style: include_str!("../../../form/src/style.css"),
    logic: include_str!(concat!(env!("OUT_DIR"), "/form.js")),
    app: include_str!(concat!(env!("OUT_DIR"), "/form-app.js")),
};

struct Shown {
    text: String,
    json: Value,
}

impl Shown {
    fn new(lines: &[String], json: Value) -> Self {
        Self {
            text: lines.join("\n"),
            json,
        }
    }
}

pub(crate) fn run(options: &GenerateOptions) -> ExitCode {
    let mut added = None;
    let done = repository::configured(Plugins::Required)
        .and_then(|(workspace, config)| with_plugin(workspace, config, options, &mut added))
        .and_then(|(workspace, config)| match &options.generator {
            None if options.printed.html => form(&workspace, &config),
            None if !options.printed.json && axle_ui::ask::interactive() => {
                let name = picked(&workspace, &config)?;
                generated(
                    &workspace,
                    &config,
                    &name,
                    options,
                    options.framework.as_deref(),
                )
            }
            None => listed(&workspace, &config),
            Some(name) => generated(
                &workspace,
                &config,
                name,
                options,
                options.framework.as_deref(),
            ),
        });
    if let (Err(_), Some((root, change))) = (&done, &added) {
        put_back(root, change);
    }
    if options.printed.json {
        if let Ok(shown) = &done {
            let mut report = shown.json.clone();
            report["formatVersion"] = json!(crate::FORMAT_VERSION);
            axle_ui::line(&serde_json::to_string_pretty(&report).unwrap_or_default());
            return ExitCode::SUCCESS;
        }
        return output::finish(done.map(|shown| shown.text), true);
    }
    if STOPPED.load(Ordering::Relaxed) {
        axle_ui::ask::note("Stopped. Nothing was written.");
        return ExitCode::from(STOPPED_CODE);
    }
    output::finish(done.map(|shown| shown.text), false)
}

static STOPPED: AtomicBool = AtomicBool::new(false);
const STOPPED_CODE: u8 = 130;

fn stopped() -> Failed {
    STOPPED.store(true, Ordering::Relaxed);
    Failed::new("generator-variable-missing", &"stopped", "")
}

fn put_back(root: &Path, change: &Change) {
    let path = root.join(&change.file);
    let _ = match &change.before {
        Some(before) => fs::write(&path, before),
        None => fs::remove_file(&path),
    };
}

fn with_plugin(
    workspace: Workspace,
    config: Config,
    options: &GenerateOptions,
    added_to: &mut Option<(PathBuf, Change)>,
) -> Result<(Workspace, Config), Failed> {
    let Some(plugin) = [options.generator.as_deref(), options.framework.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|name| generate::missing_plugin(&config, name))
    else {
        return Ok((workspace, config));
    };
    let adding = options.add
        || (!options.printed.json
            && !options.dry_run
            && axle_ui::ask::interactive()
            && axle_ui::ask::confirm(
                &format!("The plugin {plugin} isn't added to axle.toml yet. Add it?"),
                true,
            )
            .ok_or_else(stopped)?);
    if !adding {
        return Err(generate::plugin_not_added(&plugin));
    }
    let added = add::plan(&workspace.root, &plugin, None)?;
    edits::write(&workspace.root, std::slice::from_ref(&added.change))?;
    axle_ui::ask::done(&format!(
        "Added the plugin {} from {} to axle.toml.",
        added.name, added.source
    ));
    *added_to = Some((workspace.root, added.change));
    repository::configured(Plugins::Required)
}

fn origin(workspace: &Workspace, config: &Config, origin: &Origin) -> Value {
    match origin {
        Origin::BuiltIn => json!({ "kind": "builtIn" }),
        Origin::Repository => json!({ "kind": "repository" }),
        Origin::Plugin(plugin) => json!({
            "kind": "plugin",
            "plugin": plugin,
            "title": generate::plugin_title(workspace, config, plugin),
        }),
    }
}

const fn creating(kind: Kind) -> Creates {
    match kind {
        Kind::App => Creates::App,
        Kind::Package => Creates::Package,
    }
}

fn variable(variable: &Variable, packages: &[String]) -> Value {
    let choices = match &variable.choices {
        Some(Choices::Packages) => json!(packages),
        Some(Choices::Listed(listed)) => json!(listed),
        None => Value::Null,
    };
    let when: serde_json::Map<String, Value> = variable
        .when
        .iter()
        .map(|condition| (condition.variable.clone(), json!(condition.values)))
        .collect();
    json!({
        "name": variable.name,
        "prompt": variable.prompt,
        "help": variable.help,
        "kind": variable.kind.name(),
        "default": variable.default,
        "choices": choices,
        "titles": variable.titles,
        "pattern": variable.pattern(),
        "group": variable.group,
        "advanced": variable.advanced,
        "when": when,
    })
}

fn described(workspace: &Workspace, config: &Config, generator: &Listed) -> Result<Value, Failed> {
    let chosen = generate::find(workspace, config, &generator.name)?;
    let variables: Vec<Value> = chosen
        .variables(workspace)
        .iter()
        .map(|found| variable(found, &generate::packages(workspace, found)))
        .collect();
    let folder = match chosen {
        Chosen::Move => "required",
        Chosen::Remove => "none",
        _ => "optional",
    };
    let kind = match chosen {
        Chosen::App => Some(Kind::App),
        Chosen::Package => Some(Kind::Package),
        _ => None,
    };
    let mut starters: Vec<Value> = kind
        .into_iter()
        .flat_map(app::offered)
        .map(|framework| json!({ "name": framework.name, "title": framework.title }))
        .collect();
    if let Some(kind) = kind {
        starters.extend(
            generate::creators(workspace, config, creating(kind))?
                .into_iter()
                .map(|generator| {
                    json!({
                        "name": generator.name,
                        "title": format!("{}, from {}", generator.description, generator.name),
                        "generator": true,
                    })
                }),
        );
    }
    let creates = match &chosen {
        Chosen::Custom(generator) => generator.creates.map(Creates::name),
        _ => None,
    };
    Ok(json!({
        "name": generator.name,
        "description": generator.description,
        "origin": origin(workspace, config, &generator.origin),
        "variables": variables,
        "creates": creates,
        "folder": folder,
        "starters": starters,
    }))
}

fn addable(listed: &catalog::Listed) -> impl Iterator<Item = Value> {
    listed.generators.iter().map(|generator| {
        json!({
            "name": format!("{}:{generator}", listed.name),
            "description": format!("Comes with the {} plugin, which isn't added yet", listed.name),
            "origin": {
                "kind": "notAdded",
                "plugin": listed.name,
                "about": listed.description,
                "official": listed.official,
            },
            "variables": [],
            "creates": null,
            "folder": "none",
            "starters": [],
        })
    })
}

fn every(workspace: &Workspace, config: &Config) -> Result<Vec<Value>, Failed> {
    let mut found = generate::list(workspace, config)?
        .iter()
        .map(|generator| described(workspace, config, generator))
        .collect::<Result<Vec<_>, _>>()?;
    found.extend(generate::addable_plugins(config).iter().flat_map(addable));
    Ok(found)
}

fn form(workspace: &Workspace, config: &Config) -> Result<Shown, Failed> {
    let generators = every(workspace, config)?;
    let repository = workspace
        .root
        .file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned());
    let page = FORM.with(&json!({ "repository": repository, "generators": generators }));
    Ok(Shown::new(&[page], Value::Null))
}

fn picked(workspace: &Workspace, config: &Config) -> Result<String, Failed> {
    let generators = generate::list(workspace, config)?;
    let choices: Vec<Choice> = generators
        .iter()
        .map(|generator| Choice::new(&generator.name, &generator.description))
        .collect();
    let chosen = axle_ui::ask::select("Which generator?", &choices, 0).ok_or_else(stopped)?;
    Ok(generators[chosen].name.clone())
}

fn listed(workspace: &Workspace, config: &Config) -> Result<Shown, Failed> {
    let generators = generate::list(workspace, config)?;
    let width = |field: fn(&Listed) -> &str| {
        generators
            .iter()
            .map(|generator| field(generator).chars().count())
            .max()
            .unwrap_or_default()
    };
    let (names, descriptions) = (
        width(|generator| &generator.name),
        width(|generator| &generator.description),
    );
    let mut lines: Vec<String> = generators
        .iter()
        .map(|generator| {
            let origin = match &generator.origin {
                Origin::BuiltIn => "built in".to_owned(),
                Origin::Repository => "this repository".to_owned(),
                Origin::Plugin(plugin) => format!("plugin {plugin}"),
            };
            format!(
                "{BOLD}{:names$}{BOLD:#}  {:descriptions$}  {DIM}({origin}){DIM:#}",
                generator.name, generator.description
            )
        })
        .collect();
    let available = generate::addable_plugins(config);
    let width = available
        .iter()
        .map(|listed| listed.name.chars().count())
        .max()
        .unwrap_or_default();
    for (official, kind) in [(true, "Official"), (false, "Community")] {
        let shown: Vec<&catalog::Listed> = available
            .iter()
            .filter(|listed| listed.official == official)
            .collect();
        if shown.is_empty() {
            continue;
        }
        lines.push(String::new());
        lines.push(format!(
            "{kind} plugins you can add, with their generators:"
        ));
        lines.extend(shown.iter().map(|listed| {
            format!(
                "  {BOLD}{:width$}{BOLD:#}  {}",
                listed.name,
                listed.generators.join(", ")
            )
        }));
    }
    lines.push(String::new());
    lines.push(
        match available
            .first()
            .and_then(|listed| Some((&listed.name, listed.generators.first()?)))
        {
            Some((plugin, generator)) => format!(
                "Run axle generate <generator> to use one. A generator of a plugin you can add, such as {plugin}:{generator}, adds the plugin first."
            ),
            None => "Run axle generate <generator> to use one.".to_owned(),
        },
    );
    Ok(Shown::new(
        &lines,
        json!({ "generators": every(workspace, config)? }),
    ))
}

fn generated(
    workspace: &Workspace,
    config: &Config,
    name: &str,
    options: &GenerateOptions,
    framework: Option<&str>,
) -> Result<Shown, Failed> {
    let asking = axle_ui::ask::interactive() && !options.printed.json;
    let chosen = generate::find(workspace, config, name)?;
    let kind = match chosen {
        Chosen::App => Some(Kind::App),
        Chosen::Package => Some(Kind::Package),
        Chosen::Ci | Chosen::Move | Chosen::Remove | Chosen::Custom(_) => None,
    };
    if let (Some(kind), Some(target)) = (kind, framework.filter(|given| given.contains(':'))) {
        return handed(workspace, config, target, options, kind);
    }
    if kind.is_none() && (framework.is_some() || options.copy.is_some()) {
        return Err(Failed::new(
            "generator-variable-invalid",
            &format!("--with and --copy are for generators app and package, not {name}"),
            "Leave them out, or run axle generate app.",
        ));
    }
    let source = match kind {
        Some(kind) => match starting_point(workspace, config, options, framework, kind, asking)? {
            Some(Start::Generator(target)) => {
                return handed(workspace, config, &target, options, kind);
            }
            Some(Start::From(source)) => Some(source),
            None => None,
        },
        None => None,
    };
    let values = values(workspace, &chosen, options, asking)?;
    let folder = folder(workspace, &chosen, &values, options, asking)?;
    if let (Some(source), Some(kind)) = (source, kind) {
        return started(
            workspace,
            config,
            &values,
            options,
            folder.as_deref(),
            &source,
            kind,
        );
    }
    if matches!(chosen, Chosen::Move | Chosen::Remove) {
        return relocated(
            workspace,
            config,
            &chosen,
            &values,
            folder.as_deref(),
            options,
        );
    }
    let planned = generate::plan(workspace, config, &chosen, &values, folder.as_deref())?;
    written(workspace, config, options, &planned)
}

struct Finishing<'a> {
    folders: Vec<String>,
    install: bool,
    detect: bool,
    next: &'a [String],
}

fn touched(workspace: &Workspace, changes: &[Change], created: Option<&str>) -> Vec<String> {
    let mut folders: Vec<String> = created.map(str::to_owned).into_iter().collect();
    for change in changes {
        let found = workspace
            .packages
            .iter()
            .map(|package| package.path.to_string())
            .filter(|path| !path.is_empty() && change.file.starts_with(&format!("{path}/")))
            .max_by_key(String::len);
        if let Some(found) = found
            && !folders.contains(&found)
        {
            folders.push(found);
        }
    }
    folders
}

fn manifests_changed(changes: &[Change]) -> bool {
    changes
        .iter()
        .any(|change| change.file == "package.json" || change.file.ends_with("/package.json"))
}

fn finish(
    workspace: &Workspace,
    config: &Config,
    options: &GenerateOptions,
    finishing: &Finishing<'_>,
) -> (Vec<String>, Vec<String>, Value) {
    let install_line = format!("Run {} install", workspace.package_manager.program());
    let mut lines = Vec::new();
    let mut report =
        json!({ "installed": false, "leftOff": [], "pluginsAdded": [], "formatted": [] });
    let mut next: Vec<String> = finishing.next.to_vec();
    if options.no_install || options.dry_run {
        if options.no_install
            && finishing.install
            && workspace.package_manager == PackageManager::Pnpm
        {
            if !next.iter().any(|line| line.starts_with(&install_line)) {
                next.push(format!(
                    "{install_line} to install what the new code needs."
                ));
            }
            next.push(
                "If pnpm install stops at build scripts it hasn't been told about, run pnpm approve-builds to choose which run.".to_owned(),
            );
        }
        report["next"] = json!(next);
        return (lines, next, report);
    }
    let root = &workspace.root;
    if finishing.install {
        match finish::install(root, workspace.package_manager, true) {
            Ok(installed) => {
                next.retain(|line| !line.starts_with(&install_line));
                lines.push(format!(
                    "Installed the dependencies with {}.",
                    workspace.package_manager.program()
                ));
                if let Some(note) = installed.note() {
                    lines.push(format!("{note}."));
                }
                report["installed"] = json!(true);
                report["leftOff"] = json!(installed.left_off);
                report["built"] = json!(installed.built);
            }
            Err(failed) => {
                axle_ui::warning(&failed.message, &failed.hint);
                report["next"] = json!(next);
                return (lines, next, report);
            }
        }
    }
    if finishing.detect {
        let added: Vec<String> = config
            .plugins
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        let mut plugins = Vec::new();
        for plugin in finish::detected(root, &finishing.folders, &added) {
            match finish::add_plugin(root, &plugin) {
                Ok(()) => plugins.push(plugin),
                Err(failed) => axle_ui::warning(&failed.message, &failed.hint),
            }
        }
        if !plugins.is_empty() {
            lines.push(format!(
                "Added the plugin{} {} to axle.toml, which know{} how to run what the new code uses.",
                if plugins.len() == 1 { "" } else { "s" },
                plugins.join(", "),
                if plugins.len() == 1 { "s" } else { "" }
            ));
        }
        report["pluginsAdded"] = json!(plugins);
    }
    let packages = finish::formatted(root, &finishing.folders);
    if !packages.is_empty() {
        match finish::format(root, &packages) {
            Ok(()) => {
                lines.push(format!("Formatted {}.", packages.join(", ")));
                report["formatted"] = json!(packages);
            }
            Err(failed) => axle_ui::warning(&failed.message, &failed.hint),
        }
    }
    report["next"] = json!(next);
    (lines, next, report)
}

fn merged(mut json: Value, finished: Value) -> Value {
    if let (Some(json), Value::Object(finished)) = (json.as_object_mut(), finished) {
        json.extend(finished);
    }
    json
}

fn written(
    workspace: &Workspace,
    config: &Config,
    options: &GenerateOptions,
    planned: &Planned,
) -> Result<Shown, Failed> {
    if !options.dry_run {
        edits::write(&workspace.root, &planned.changes)?;
    }
    let mut lines = if options.dry_run {
        output::diffs(&planned.changes)
    } else {
        output::edited(&planned.changes)
    };
    if let Some(created) = planned
        .created
        .as_ref()
        .filter(|_| !Shared::of(workspace).is_empty())
    {
        lines.push(String::new());
        lines.push(if options.dry_run {
            format!("Would link {created} to the config packages.")
        } else {
            format!("Linked {created} to the config packages.")
        });
        for kept in &planned.kept {
            lines.push(format!(
                "Kept {kept}; extend the config package there to share its rules"
            ));
        }
    }
    let (done, next, finished) = finish(
        workspace,
        config,
        options,
        &Finishing {
            folders: touched(workspace, &planned.changes, planned.created.as_deref()),
            install: manifests_changed(&planned.changes),
            detect: manifests_changed(&planned.changes),
            next: &planned.next,
        },
    );
    let (done, next) = if options.dry_run {
        (Vec::new(), vec![NOT_WRITTEN.to_owned()])
    } else {
        (done, next)
    };
    if !done.is_empty() {
        lines.push(String::new());
        lines.extend(done);
    }
    if !next.is_empty() {
        lines.push(String::new());
        lines.extend(next);
    }
    Ok(Shown::new(
        &lines,
        merged(
            json!({
                "dryRun": options.dry_run,
                "folder": planned.created,
                "kept": planned.kept,
                "changes": changes(&planned.changes),
            }),
            finished,
        ),
    ))
}

fn handed(
    workspace: &Workspace,
    config: &Config,
    target: &str,
    options: &GenerateOptions,
    kind: Kind,
) -> Result<Shown, Failed> {
    if let Some(plugin) = generate::missing_plugin(config, target) {
        return Err(generate::plugin_not_added(&plugin));
    }
    let creators = generate::creators(workspace, config, creating(kind))?;
    if !creators.iter().any(|generator| generator.name == target) {
        let generator = match kind {
            Kind::App => generate::APP,
            Kind::Package => generate::PACKAGE,
        };
        return Err(Failed::new(
            "unknown-framework",
            &format!(
                "axle generate {generator} can't start from {target}, which isn't a plugin generator that creates {}",
                match kind {
                    Kind::App => "an app",
                    Kind::Package => "a package",
                }
            ),
            "Run axle generate to list the generators, and choose one that creates it.",
        ));
    }
    generated(workspace, config, target, options, None)
}

fn changes(changes: &[Change]) -> Vec<Value> {
    changes
        .iter()
        .map(|change| {
            json!({
                "file": change.file,
                "created": change.before.is_none(),
                "diff": change.diff(),
                "contents": change.before.is_none().then_some(&change.after),
            })
        })
        .collect()
}

enum Source {
    Framework(Framework),
    Copy(String),
}

enum Start {
    From(Source),
    Generator(String),
}

fn starting_point(
    workspace: &Workspace,
    config: &Config,
    options: &GenerateOptions,
    framework: Option<&str>,
    kind: Kind,
    asking: bool,
) -> Result<Option<Start>, Failed> {
    if let Some(name) = framework {
        return Ok(Some(Start::From(Source::Framework(app::framework(
            name, kind,
        )?))));
    }
    if let Some(source) = &options.copy {
        return Ok(Some(Start::From(Source::Copy(source.clone()))));
    }
    if !asking {
        return Ok(None);
    }
    let offered: Vec<Framework> = app::offered(kind).collect();
    let creators: Vec<Generator> = generate::creators(workspace, config, creating(kind))?;
    let mut choices: Vec<Choice> = offered
        .iter()
        .map(|framework| Choice::new(framework.name, framework.title))
        .chain(
            creators
                .iter()
                .map(|generator| Choice::new(&generator.name, &generator.description)),
        )
        .collect();
    choices.push(Choice::new(
        "empty",
        "A package.json and a source file to start from",
    ));
    let question = match kind {
        Kind::App => "Which framework?",
        Kind::Package => "What kind of package?",
    };
    let chosen = axle_ui::ask::select(question, &choices, 0).ok_or_else(stopped)?;
    Ok(offered
        .get(chosen)
        .map(|framework| Start::From(Source::Framework(*framework)))
        .or_else(|| {
            creators
                .get(chosen - offered.len())
                .map(|generator| Start::Generator(generator.name.clone()))
        }))
}

fn folder(
    workspace: &Workspace,
    chosen: &Chosen,
    values: &BTreeMap<String, String>,
    options: &GenerateOptions,
    asking: bool,
) -> Result<Option<String>, Failed> {
    if options.folder.is_some() || !asking {
        return Ok(options.folder.clone());
    }
    let name = values.get(NAME).map_or("", String::as_str);
    let Some(suggested) = generate::suggested_folder(workspace, chosen, name) else {
        return Ok(None);
    };
    let inside = |answer: &str| {
        axle_generate::inside("", answer)
            .map(|_| ())
            .ok_or_else(|| "give a folder inside the workspace".to_owned())
    };
    axle_ui::ask::input("Where should it go?", &suggested, inside)
        .map(Some)
        .ok_or_else(stopped)
}

fn created(folder: &str, took: Option<Duration>, kept: &[String]) -> Vec<String> {
    let created = format!("Created {BOLD}{folder}{BOLD:#}");
    let mut lines = match took {
        Some(took) => vec![
            String::new(),
            axle_ui::passed(&format!("{created} in {}", axle_ui::duration(took))),
        ],
        None => vec![created],
    };
    lines.extend(kept.iter().map(|kept| {
        format!(
            "Kept {kept} from the framework; extend the config package there to share its rules"
        )
    }));
    lines
}

fn started(
    workspace: &Workspace,
    config: &Config,
    values: &BTreeMap<String, String>,
    options: &GenerateOptions,
    folder: Option<&str>,
    source: &Source,
    kind: Kind,
) -> Result<Shown, Failed> {
    let name = values.get(NAME).map_or("", String::as_str);
    let folder = app::folder(workspace, name, folder, kind)?;
    let would = |action: String, json: Value| {
        Shown::new(
            &[
                format!("Would {action} and link {folder} to the config packages."),
                String::new(),
                NOT_WRITTEN.to_owned(),
            ],
            json,
        )
    };
    let mut took = None;
    match source {
        Source::Framework(Framework {
            name: framework,
            starter: Starter::Template(path),
            ..
        }) => {
            if options.dry_run {
                return Ok(would(
                    format!("copy the {framework} template into {folder}"),
                    json!({ "dryRun": true, "folder": folder, "template": framework }),
                ));
            }
            app::from_template(workspace, path, &folder)?;
        }
        Source::Framework(Framework {
            starter: Starter::Tool { package, arguments },
            ..
        }) => {
            let command = app::command(workspace, package, arguments, name, &folder);
            let place = match app::parent(&folder) {
                "" => String::new(),
                parent => format!(" in {parent}"),
            };
            if options.dry_run {
                return Ok(would(
                    format!("run {BOLD}{}{BOLD:#}{place}", command.join(" ")),
                    json!({ "dryRun": true, "folder": folder, "command": command }),
                ));
            }
            if !options.printed.json {
                axle_ui::line(&format!(
                    "Running {BOLD}{}{BOLD:#}{place}",
                    command.join(" ")
                ));
            }
            let began = Instant::now();
            app::scaffold(workspace, &command, &folder)?;
            took = Some(began.elapsed());
        }
        Source::Copy(given) => {
            let copied = app::copied(workspace, given)?;
            if options.dry_run {
                return Ok(would(
                    format!("copy {given} into {folder}"),
                    json!({ "dryRun": true, "folder": folder, "copy": given }),
                ));
            }
            app::copy(workspace, &copied, &folder)?;
        }
    }
    let linking = app::link(workspace, name, &folder)?;
    let mut lines = created(&folder, took, &linking.kept);
    let next = [format!(
        "Run {} install to link it into the workspace.",
        workspace.package_manager.program()
    )];
    let (done, next, finished) = finish(
        workspace,
        config,
        options,
        &Finishing {
            folders: vec![folder.clone()],
            install: true,
            detect: true,
            next: &next,
        },
    );
    for part in [done, next] {
        if !part.is_empty() {
            lines.push(String::new());
            lines.extend(part);
        }
    }
    Ok(Shown::new(
        &lines,
        merged(
            json!({ "dryRun": false, "folder": folder, "kept": linking.kept }),
            finished,
        ),
    ))
}

fn relocated(
    workspace: &Workspace,
    config: &Config,
    chosen: &Chosen,
    values: &BTreeMap<String, String>,
    folder: Option<&str>,
    options: &GenerateOptions,
) -> Result<Shown, Failed> {
    let dry_run = options.dry_run;
    let relocation = generate::relocation(workspace, chosen, values, folder)?;
    let what = match &relocation.to {
        Some(to) => format!("{} to {to}", relocation.from),
        None => relocation.from.clone(),
    };
    let moving = relocation.to.is_some();
    let mut lines = if dry_run {
        let verb = if moving { "move" } else { "remove" };
        let mut lines = vec![format!("Would {verb} {BOLD}{what}{BOLD:#}")];
        lines.extend(output::diffs(&relocation.changes));
        lines
    } else {
        relocate::apply(workspace, &relocation)?;
        let verb = if moving { "Moved" } else { "Removed" };
        let mut lines = vec![format!("{verb} {BOLD}{what}{BOLD:#}")];
        lines.extend(output::edited(&relocation.changes));
        lines
    };
    let (done, next, finished) = finish(
        workspace,
        config,
        options,
        &Finishing {
            folders: Vec::new(),
            install: true,
            detect: false,
            next: &relocation.next,
        },
    );
    let next = if dry_run {
        vec![NOT_WRITTEN.to_owned()]
    } else {
        next
    };
    for part in [done, next] {
        if !part.is_empty() {
            lines.push(String::new());
            lines.extend(part);
        }
    }
    Ok(Shown::new(
        &lines,
        merged(
            json!({
                "dryRun": dry_run,
                "from": relocation.from,
                "to": relocation.to,
                "changes": changes(&relocation.changes),
            }),
            finished,
        ),
    ))
}

fn values(
    workspace: &Workspace,
    chosen: &Chosen,
    options: &GenerateOptions,
    asking: bool,
) -> Result<BTreeMap<String, String>, Failed> {
    let invalid = |variable: &str, value: &str, reason: String| {
        Failed::from(Error::Invalid {
            generator: chosen.name().to_owned(),
            variable: variable.to_owned(),
            value: value.to_owned(),
            reason,
        })
    };
    let variables = chosen.variables(workspace);
    let mut given = given(chosen, options, &variables)?;
    let mut values = BTreeMap::new();
    for variable in &variables {
        let packages = generate::packages(workspace, variable);
        let shown = variable.shown(&values);
        let value = match given.remove(&variable.name) {
            Some(value) => {
                variable
                    .check(&value, &packages)
                    .map_err(|reason| invalid(&variable.name, &value, reason))?;
                value
            }
            None if !shown || (asking && variable.advanced) => variable.unset(),
            None if asking => ask(variable, &packages)?,
            None => match (&variable.default, variable.kind) {
                (Some(default), _) => default.clone(),
                (None, VariableKind::YesNo | VariableKind::Choices) => variable.unset(),
                (None, VariableKind::Text | VariableKind::Choice) => {
                    return Err(Error::Missing {
                        generator: chosen.name().to_owned(),
                        variable: variable.name.clone(),
                    }
                    .into());
                }
            },
        };
        values.insert(variable.name.clone(), value);
    }
    Ok(values)
}

fn given(
    chosen: &Chosen,
    options: &GenerateOptions,
    variables: &[Variable],
) -> Result<BTreeMap<String, String>, Failed> {
    let mut given = BTreeMap::new();
    for set in &options.set {
        let Some((variable, value)) = set.split_once('=') else {
            return Err(Failed::new(
                "generator-variable-invalid",
                &format!("--set {set} needs a variable and its value"),
                "Write it as --set <variable>=<value>.",
            ));
        };
        given.insert(variable.to_owned(), value.to_owned());
    }
    if let Some(name) = &options.name
        && given.insert(NAME.to_owned(), name.clone()).is_some()
    {
        return Err(Error::Invalid {
            generator: chosen.name().to_owned(),
            variable: NAME.to_owned(),
            value: name.clone(),
            reason: "it's given twice, as NAME and with --set".to_owned(),
        }
        .into());
    }
    if let Some(unknown) = given
        .keys()
        .find(|given| !variables.iter().any(|variable| &variable.name == *given))
    {
        let known: Vec<&str> = variables
            .iter()
            .map(|variable| variable.name.as_str())
            .collect();
        return Err(Failed::new(
            "generator-variable-invalid",
            &format!(
                "generator {} has no variable named {unknown}",
                chosen.name()
            ),
            &if known.is_empty() {
                "Leave out --set; it takes no variables.".to_owned()
            } else {
                format!("Set one of its variables instead: {}.", known.join(", "))
            },
        ));
    }
    Ok(given)
}

fn ask(variable: &Variable, packages: &[String]) -> Result<String, Failed> {
    let missing = stopped;
    if let Some(help) = &variable.help {
        axle_ui::ask::helped(help);
    }
    let offered = variable.offered(packages).unwrap_or_default();
    let choices: Vec<Choice> = offered
        .iter()
        .map(|choice| {
            let title = variable.title(choice);
            Choice::new(choice.as_str(), if title == choice { "" } else { title })
        })
        .collect();
    let default = variable.default.clone().unwrap_or_default();
    match variable.kind {
        VariableKind::YesNo => axle_ui::ask::confirm(&variable.prompt, default == YES)
            .map(|yes| if yes { YES } else { NO }.to_owned())
            .ok_or_else(missing),
        VariableKind::Choice => {
            let start = offered
                .iter()
                .position(|choice| *choice == default)
                .unwrap_or_default();
            axle_ui::ask::select(&variable.prompt, &choices, start)
                .map(|index| offered[index].clone())
                .ok_or_else(missing)
        }
        VariableKind::Choices => {
            let picked: Vec<usize> = axle_generate::split(&default)
                .filter_map(|wanted| offered.iter().position(|choice| choice == wanted))
                .collect();
            axle_ui::ask::pick(&variable.prompt, &choices, &picked)
                .map(|picked| {
                    let values: Vec<String> = picked
                        .into_iter()
                        .map(|index| offered[index].clone())
                        .collect();
                    axle_generate::joined(&values)
                })
                .ok_or_else(missing)
        }
        VariableKind::Text => axle_ui::ask::input(&variable.prompt, &default, |value| {
            variable.check(value, packages)
        })
        .ok_or_else(missing),
    }
}
