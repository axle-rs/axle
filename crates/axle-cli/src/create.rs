use std::path::{Path, PathBuf};
use std::process::ExitCode;

use axle_engine::Failed;
use axle_engine::create::{self, Choices, MANAGERS, PROVIDERS, Template, Templates};
use axle_engine::finish;
use axle_engine::tooling::{Formatter, Linter};
use axle_repository::PackageManager;
use axle_ui::BOLD;
use axle_ui::ask::{self, Choice};

use crate::arguments::{Ci, CreateOptions, FormatterChoice, LinterChoice, Manager};

const DEFAULT_FOLDER: &str = "my-monorepo";
const DEFAULT_TEMPLATE: &str = "empty";
const CANCELLED: u8 = 130;

enum Stop {
    Failed(Failed),
    Cancelled,
}

impl From<Failed> for Stop {
    fn from(failed: Failed) -> Self {
        Self::Failed(failed)
    }
}

fn answer<T>(answer: Option<T>) -> Result<T, Stop> {
    answer.ok_or(Stop::Cancelled)
}

pub(crate) fn run(options: &CreateOptions) -> ExitCode {
    match created(options) {
        Ok(text) => {
            axle_ui::line(&text);
            ExitCode::SUCCESS
        }
        Err(Stop::Failed(failed)) => {
            axle_ui::error(&failed.message, &failed.hint);
            ExitCode::FAILURE
        }
        Err(Stop::Cancelled) => {
            ask::note("Stopped. Nothing was created.");
            ExitCode::from(CANCELLED)
        }
    }
}

const fn package_manager(manager: Manager) -> PackageManager {
    match manager {
        Manager::Pnpm => PackageManager::Pnpm,
        Manager::Npm => PackageManager::Npm,
        Manager::Yarn => PackageManager::Yarn,
        Manager::Bun => PackageManager::Bun,
        Manager::Nub => PackageManager::Nub,
        Manager::Aube => PackageManager::Aube,
    }
}

const fn provider(ci: Ci) -> Option<&'static str> {
    match ci {
        Ci::Github => Some("github"),
        Ci::Gitlab => Some("gitlab"),
        Ci::Bitbucket => Some("bitbucket"),
        Ci::None => None,
    }
}

fn absolute(folder: &Path) -> PathBuf {
    std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf())
}

fn folder_problem(folder: &Path) -> Failed {
    let reason = create::check_folder(&absolute(folder))
        .err()
        .unwrap_or_default();
    Failed::new(
        "create-folder-not-empty",
        &format!(
            "can't create the monorepo in {}: {reason}",
            folder.display()
        ),
        "Give axle create a new or empty folder whose name is a valid package name.",
    )
}

fn suggested_folder() -> String {
    let here = absolute(Path::new("."));
    if create::check_folder(&here).is_ok() {
        ".".to_owned()
    } else {
        DEFAULT_FOLDER.to_owned()
    }
}

fn folder(options: &CreateOptions, asking: bool) -> Result<PathBuf, Stop> {
    let folder = match &options.folder {
        Some(folder) => folder.clone(),
        None if asking => PathBuf::from(answer(ask::input(
            "Where should the monorepo go?",
            &suggested_folder(),
            |given| create::check_folder(&absolute(Path::new(given))),
        ))?),
        None => PathBuf::from(DEFAULT_FOLDER),
    };
    if create::check_folder(&absolute(&folder)).is_err() {
        return Err(folder_problem(&folder).into());
    }
    Ok(folder)
}

fn template<'a>(
    templates: &'a Templates,
    options: &CreateOptions,
    asking: bool,
) -> Result<&'a Template, Stop> {
    if let Some(name) = &options.template {
        return Ok(templates.find(name)?);
    }
    if !asking {
        return Ok(templates.find(DEFAULT_TEMPLATE)?);
    }
    let kinds = templates.kinds();
    let choices: Vec<Choice> = kinds
        .iter()
        .map(|kind| Choice::new(kind.title(), kind.description()))
        .collect();
    let kind = kinds[answer(ask::select("What are you building?", &choices, 0))?];
    let offered = templates.of(kind);
    if let [only] = offered.as_slice() {
        return Ok(only);
    }
    let choices: Vec<Choice> = offered
        .iter()
        .map(|template| Choice::new(&template.title, &template.description))
        .collect();
    Ok(offered[answer(ask::select("Which template?", &choices, 0))?])
}

fn manager(
    options: &CreateOptions,
    asking: bool,
    user_agent: Option<&str>,
) -> Result<PackageManager, Stop> {
    if let Some(manager) = options.package_manager {
        return Ok(package_manager(manager));
    }
    let default = create::default_manager(user_agent);
    if !asking {
        return Ok(default);
    }
    let choices: Vec<Choice> = MANAGERS
        .iter()
        .map(|&manager| {
            let hint = if create::installed(manager) {
                ""
            } else {
                "not installed"
            };
            Choice::new(manager.program(), hint)
        })
        .collect();
    let chosen = MANAGERS
        .iter()
        .position(|&manager| manager == default)
        .unwrap_or_default();
    Ok(MANAGERS[answer(ask::select("Which package manager?", &choices, chosen))?])
}

const fn chosen_linter(choice: LinterChoice) -> Linter {
    match choice {
        LinterChoice::OxlintEslint => Linter::OxlintAndEslint,
        LinterChoice::Oxlint => Linter::Oxlint,
        LinterChoice::Eslint => Linter::Eslint,
        LinterChoice::Biome => Linter::Biome,
        LinterChoice::None => Linter::None,
    }
}

const fn chosen_formatter(choice: FormatterChoice) -> Formatter {
    match choice {
        FormatterChoice::Prettier => Formatter::Prettier,
        FormatterChoice::Oxfmt => Formatter::Oxfmt,
        FormatterChoice::None => Formatter::None,
    }
}

fn linter(options: &CreateOptions, asking: bool) -> Result<Linter, Stop> {
    if let Some(choice) = options.linter {
        return Ok(chosen_linter(choice));
    }
    if !asking {
        return Ok(Linter::OxlintAndEslint);
    }
    let choices: Vec<Choice> = Linter::ALL
        .iter()
        .map(|linter| Choice::new(linter.title(), linter.description()))
        .collect();
    Ok(Linter::ALL[answer(ask::select("Which linter?", &choices, 0))?])
}

fn formatter(options: &CreateOptions, asking: bool, linter: Linter) -> Result<Formatter, Stop> {
    if linter == Linter::Biome {
        return Ok(Formatter::None);
    }
    if let Some(choice) = options.formatter {
        return Ok(chosen_formatter(choice));
    }
    if !asking {
        return Ok(Formatter::Prettier);
    }
    let choices: Vec<Choice> = Formatter::ALL
        .iter()
        .map(|formatter| Choice::new(formatter.title(), formatter.description()))
        .collect();
    Ok(Formatter::ALL[answer(ask::select("Which formatter?", &choices, 0))?])
}

fn ci(options: &CreateOptions, asking: bool) -> Result<Option<&'static str>, Stop> {
    if let Some(ci) = options.ci {
        return Ok(provider(ci));
    }
    if !asking {
        return Ok(None);
    }
    let mut choices: Vec<Choice> = PROVIDERS
        .iter()
        .map(|(_, title)| Choice::new(*title, ""))
        .collect();
    choices.push(Choice::new("None", "add one later with axle generate ci"));
    let chosen = answer(ask::select("Which CI service?", &choices, 0))?;
    Ok(PROVIDERS.get(chosen).map(|(name, _)| *name))
}

fn confirmed(skip: bool, asking: bool, question: &str) -> Result<bool, Stop> {
    if skip {
        return Ok(false);
    }
    if !asking {
        return Ok(true);
    }
    answer(ask::confirm(question, true))
}

fn shown(folder: &Path) -> String {
    let text = folder.display().to_string();
    if text.contains(char::is_whitespace) {
        format!("\"{text}\"")
    } else {
        text
    }
}

fn created(options: &CreateOptions) -> Result<String, Stop> {
    let asking = !options.yes && ask::interactive();
    let user_agent = std::env::var("npm_config_user_agent").ok();
    let user_agent = user_agent.as_deref();
    let folder = folder(options, asking)?;
    let working = ask::working("Downloading the templates");
    let templates = create::templates();
    working.stop();
    let templates = templates?;
    let template = template(&templates, options, asking)?;
    let manager = manager(options, asking, user_agent)?;
    let linter = linter(options, asking)?;
    let formatter = formatter(options, asking, linter)?;
    let ci = ci(options, asking)?;
    let git = confirmed(options.no_git, asking, "Set up a Git repository?")?;
    let install = confirmed(options.no_install, asking, "Install the dependencies?")?;
    let target = absolute(&folder);
    let version = create::manager_version(manager, user_agent);
    create::write(
        &templates,
        template,
        &target,
        Choices {
            manager,
            version: version.as_deref(),
            linter,
            formatter,
        },
    )?;
    let name = target.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    ask::done(&format!(
        "Created {BOLD}{name}{BOLD:#} from the {} template",
        template.title
    ));
    let later = add_plugins(&target, &template.plugins, manager);
    let installed = install && installed(&target, manager);
    set_up(&target, ci, git, installed);
    Ok(next_steps(&folder, &target, manager, installed, &later))
}

fn add_plugins(target: &Path, plugins: &[String], manager: PackageManager) -> Vec<String> {
    let mut later = Vec::new();
    for plugin in plugins {
        let working = ask::working(&format!("Adding the {plugin} plugin"));
        match finish::add_plugin(target, plugin) {
            Ok(()) => working.done(&format!("Added the {BOLD}{plugin}{BOLD:#} plugin")),
            Err(failed) => {
                working.stop();
                axle_ui::warning(&failed.message, "");
                later.push(format!("{} add {plugin}", create::axle_command(manager)));
            }
        }
    }
    later
}

fn installed(target: &Path, manager: PackageManager) -> bool {
    ask::note(&format!(
        "Installing the dependencies with {}",
        manager.program()
    ));
    match finish::install(target, manager, false) {
        Ok(installed) => {
            ask::done("Installed the dependencies");
            left_off(&installed.left_off);
            true
        }
        Err(failed) => {
            axle_ui::warning(&failed.message, &failed.hint);
            false
        }
    }
}

pub(crate) fn left_off(names: &[String]) {
    if names.is_empty() {
        return;
    }
    ask::note(&format!(
        "Left the build scripts of {} off in pnpm-workspace.yaml; set one to true under allowBuilds if it needs to run",
        names.join(", ")
    ));
}

fn set_up(target: &Path, ci: Option<&str>, git: bool, installed: bool) {
    if let Some(provider) = ci {
        match create::ci(target, provider) {
            Ok(files) => ask::done(&format!("Wrote {BOLD}{}{BOLD:#}", files.join(", "))),
            Err(failed) => axle_ui::warning(&failed.message, &failed.hint),
        }
    }
    if installed && scripts(target).iter().any(|name| name == "format") {
        let working = ask::working("Formatting the files");
        match finish::format(target, &[]) {
            Ok(()) => working.done("Formatted the files"),
            Err(failed) => {
                working.stop();
                axle_ui::warning(&failed.message, &failed.hint);
            }
        }
    }
    if git {
        match create::git(target) {
            Ok(true) => ask::done("Set up a Git repository and made the first commit"),
            Ok(false) => {
                ask::done("Set up a Git repository; commit when Git knows your name and email");
            }
            Err(failed) => axle_ui::warning(&failed.message, &failed.hint),
        }
    }
}

fn next_steps(
    folder: &Path,
    target: &Path,
    manager: PackageManager,
    installed: bool,
    later: &[String],
) -> String {
    let mut next = vec![String::new(), "Next:".to_owned()];
    if folder != Path::new(".") {
        next.push(format!("  cd {}", shown(folder)));
    }
    if !installed {
        next.push(format!("  {} install", manager.program()));
    }
    next.extend(later.iter().map(|command| format!("  {command}")));
    let scripts = scripts(target);
    for script in ["dev", "build"] {
        if scripts.iter().any(|name| name == script) {
            next.push(format!("  {} {script}", create::run_command(manager)));
        }
    }
    if scripts.iter().any(|name| name == "build") {
        next.push(String::new());
        next.push("Build again and Axle replays it from its cache.".to_owned());
    } else {
        next.push(format!("  {} generate app", create::axle_command(manager)));
    }
    next.join("\n")
}

fn scripts(target: &Path) -> Vec<String> {
    std::fs::read_to_string(target.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|manifest| {
            manifest["scripts"]
                .as_object()
                .map(|scripts| scripts.keys().cloned().collect())
        })
        .unwrap_or_default()
}
