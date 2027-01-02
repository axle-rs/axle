use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs::File;
use std::io::{self, IsTerminal};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, UNIX_EPOCH};

use axle_config::{CheckInputs, CheckInputsWith, Config, LogOrder, OutputLogs, Source, Ui};
use axle_engine::Failed;
use axle_engine::caching::{self, Hook, Planned, Prepared};
use axle_engine::checking::Declared;
use axle_engine::compare;
use axle_engine::hooks;
use axle_engine::impact;
use axle_engine::plugins::{self, Outcome, Running};
use axle_profile::Profile;
use axle_query::{LastRun, Rehearsed};
use axle_repository::Workspace;
use axle_run::{
    Batcher, Control, Event, Launcher, Notice, Numbered, Observer, Options, ROOT_VARIABLE, Size,
    Status, Summary, TASKS_VARIABLE,
};
use axle_task_graph::{EXEC, Plan, ROOT, Request, TaskKind};
use axle_ui::tui::{self, Planned as Shown, Tui};
use axle_ui::{BOLD, DIM, LogFile, Output, RunLog, RunPrinter};
use serde_json::json;

use crate::arguments::{DryFormat, RunOptions};
use crate::builds;
use crate::footprints;
use crate::output::{counted, joined_or};
use crate::report::{self, Ran};
use crate::repository::{self, Plugins};
use crate::settings::{self, Chosen};

enum Report {
    Json(Output),
    Text(RunPrinter),
    Tui(Tui),
}

struct Reporter {
    report: Report,
    plugins: Running,
    profile: Option<Profile>,
    log: Option<RunLog>,
    ran: Ran,
    mentioned: Mentioned,
}

struct Mentioned {
    left_out: Vec<Vec<String>>,
    found: Vec<Vec<String>>,
}

impl Mentioned {
    fn new(left_out: Option<&[Vec<String>]>) -> Self {
        let left_out = left_out.map_or_else(Vec::new, <[Vec<String>]>::to_vec);
        Self {
            found: vec![Vec::new(); left_out.len()],
            left_out,
        }
    }

    fn record(&mut self, event: &Event) {
        let Event::Output { place, line, .. } = event else {
            return;
        };
        let (Some(left_out), Some(found)) = (self.left_out.get(*place), self.found.get_mut(*place))
        else {
            return;
        };
        for name in left_out {
            if !found.contains(name) && names(line, name) {
                found.push(name.clone());
            }
        }
    }
}

fn names(line: &[u8], name: &str) -> bool {
    let word =
        |byte: Option<&u8>| byte.is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
    let name = name.as_bytes();
    !name.is_empty()
        && line.windows(name.len()).enumerate().any(|(at, window)| {
            window == name
                && !word(at.checked_sub(1).and_then(|before| line.get(before)))
                && !word(line.get(at + name.len()))
        })
}

impl Observer for Reporter {
    fn event(&mut self, event: &Event) {
        if let Some(log) = &mut self.log {
            log.event(event);
        }
        self.ran.record(event);
        self.mentioned.record(event);
        if let Some(profile) = &mut self.profile {
            profile.record(event);
        }
        self.plugins.event(&Numbered { run: 1, event });
        match &mut self.report {
            Report::Json(output) => output.write(&[numbered(1, event).as_bytes(), b"\n"]),
            Report::Text(printer) => printer.print(event),
            Report::Tui(tui) => tui.event(event),
        }
    }

    fn idle(&mut self) {
        if let Some(log) = &self.log {
            log.flush();
        }
        match &mut self.report {
            Report::Json(output) => output.flush(),
            Report::Text(printer) => printer.flush(),
            Report::Tui(_) => {}
        }
    }
}

fn report(options: &RunOptions, finish: &Finish<'_>, names: &[String]) -> Report {
    if options.json {
        return Report::Json(Output::default());
    }
    let title = match &finish.proxy {
        Some(proxy) => format!("{} · http://{}", title(options), proxy.address),
        None => title(options),
    };
    if let Some((shown, size)) = &finish.ui
        && let Ok(tui) = Tui::start(title, shown.clone(), *size, finish.stop.clone())
    {
        return Report::Tui(tui);
    }
    Report::Text(RunPrinter::new(
        names,
        finish.chosen.log_order,
        finish.chosen.output_logs,
    ))
}

fn title(options: &RunOptions) -> String {
    if options.exec.is_empty() {
        format!("axle run {}", options.tasks.join(" "))
    } else {
        format!("axle exec {}", options.exec.join(" "))
    }
}

fn closed(tui: Tui, report: &mut Report) {
    let kept = tui.finish().unwrap_or_default();
    if let Report::Text(printer) = report {
        for event in &kept {
            printer.print(event);
        }
        printer.flush();
    }
}

fn profile_failed(path: &Path, error: &io::Error) -> Failed {
    Failed::new(
        "profile-not-written",
        &format!("couldn't write the profile to {}: {error}", path.display()),
        "Check that the folder exists and that you can write to it.",
    )
}

pub(crate) fn error(json: bool, failed: &Failed) {
    if json {
        axle_ui::line(&numbered(
            1,
            &Event::Error {
                code: failed.code,
                message: failed.message.clone(),
                hint: failed.hint.clone(),
            },
        ));
    } else {
        axle_ui::error(&failed.message, &failed.hint);
    }
}

pub(crate) fn run(options: &RunOptions) -> ExitCode {
    match prepare(options) {
        Ok(code) => code,
        Err(failed) => {
            error(
                options.json || matches!(options.dry, Some(DryFormat::Json)),
                &failed,
            );
            ExitCode::FAILURE
        }
    }
}

pub(crate) fn planned(
    options: &RunOptions,
    workspace: &Workspace,
    config: &Config,
    json: bool,
    watched: Option<&[String]>,
) -> Result<(Request, Plan), Failed> {
    let request = Request {
        tasks: options.tasks.clone(),
        filters: options.filter.clone(),
        only: options.only,
        variant: options.variant.clone(),
        shard: settings::shard(options.shard)?,
        ..Request::default()
    };
    let (mut request, found) = compare::request(
        workspace,
        config,
        request,
        options.affected,
        &(&options.compare).into(),
        &mut |warning| warn(json, &Notice::new(warning.code(), warning, warning.hint())),
    )?;
    if let Some(found) = &found
        && !json
    {
        axle_ui::line(&crate::affected::summary(found));
    }
    let make = |request: &Request| {
        if options.exec.is_empty() {
            axle_task_graph::plan(workspace, config, request)
        } else {
            axle_task_graph::exec(workspace, config, request, &options.exec)
        }
        .map_err(Failed::from)
    };
    let mut plan = make(&request)?;
    let changed = watched
        .map(|files| impact::watched(workspace, files))
        .or_else(|| found.map(|found| found.changed));
    if let Some(changed) = changed
        && plan.names_files()
    {
        request.impact = Some(Arc::new(impact::impact(workspace, changed)));
        plan = make(&request)?;
    }
    for warning in &plan.warnings {
        warn(json, &Notice::new(warning.code(), warning, warning.hint()));
    }
    Ok((request, plan))
}

fn prepare(options: &RunOptions) -> Result<ExitCode, Failed> {
    let (workspace, config) = repository::configured(Plugins::Required)?;
    let json = options.json || matches!(options.dry, Some(DryFormat::Json));
    let (request, plan) = planned(options, &workspace, &config, json, None)?;
    let mut chosen = settings::run(options, &config)?;
    chosen.caching.footprints =
        footprints::wanted(&workspace, &plan, chosen.caching.remote.as_ref());
    let mut prepared = caching::prepare(
        &workspace,
        &config,
        &plan,
        &request,
        &options.arguments,
        &chosen.caching,
    )?;
    for notice in &prepared.warnings {
        warn(json, notice);
    }
    if let Some(format) = options.dry {
        let format = if options.json {
            DryFormat::Json
        } else {
            format
        };
        dry(
            &workspace,
            &plan,
            options,
            chosen.concurrency,
            format,
            &prepared,
        );
        return Ok(ExitCode::SUCCESS);
    }
    let inherited = inherited(&workspace, &plan)?;
    if plan.tasks.is_empty() && !options.json {
        axle_ui::line("Nothing to run.");
        return Ok(ExitCode::SUCCESS);
    }
    let launcher = launcher(&workspace, &plan)?;
    let (stop, controls) = listen()?;
    let build = distributed(&workspace, &config, &plan, options, &chosen)?;
    let ui = shows_ui(&chosen, options, &plan)
        .then(|| shown(&plan))
        .and_then(|shown| tui::size(&shown).ok().map(|size| (shown, size)));
    let mut running = plugins::start(&workspace.root, &config)?;
    if let Err(hooks::Failure { failed, code }) =
        hooks::before(&workspace.root, &config.hooks.before, options.json)
    {
        error(options.json, &failed);
        return Ok(ExitCode::from(code));
    }
    let names: Vec<String> = plan.tasks.iter().map(|task| task.id.to_string()).collect();
    running.before(&names)?;
    let launch = Launch {
        launcher,
        inherited,
        arguments: options.arguments.clone(),
        batchers: plugins::batchers(&workspace.root, &config)?,
    };
    let (run_options, hook) = run_options(&workspace, &plan, &chosen, &mut prepared, launch);
    let finish = Finish {
        tasks: hook.tasks(),
        left_out: chosen
            .caching
            .strict
            .then_some(prepared.left_out.as_slice()),
        hook: &hook,
        chosen: &chosen,
        after: &config.hooks.after,
        ui,
        stop,
        proxy: crate::proxy::start(&config.proxy, &plan, options.json),
        names: &names,
        build,
    };
    execute(
        &workspace,
        &plan,
        options,
        run_options,
        &controls,
        &finish,
        running,
    )
}

fn distributed(
    workspace: &Workspace,
    config: &Config,
    plan: &Plan,
    options: &RunOptions,
    chosen: &Chosen,
) -> Result<Option<builds::Build>, Failed> {
    if !options.build.distributed {
        return Ok(None);
    }
    let (build, url) = builds::start(
        workspace,
        config,
        plan,
        &title(options),
        options.build.build_key.as_deref(),
        options.build.split.map_or(1, |count| count as usize),
        chosen.continue_mode,
    )?;
    if let (Some(url), false) = (url, options.json) {
        axle_ui::ask::note(&format!("Build: {url}"));
    }
    Ok(Some(build))
}

pub(crate) fn inherited(workspace: &Workspace, plan: &Plan) -> Result<Vec<String>, Failed> {
    let variable = |name| env::var(name).ok();
    let inherited = axle_run::inherited_tasks(
        &workspace.root,
        variable(ROOT_VARIABLE).as_deref(),
        variable(TASKS_VARIABLE).as_deref(),
    );
    match axle_run::started_by_itself(plan, &inherited) {
        Some(task) => Err(Failed::new(
            "script-starts-itself",
            &format!("{task} starts axle, which would run {task} again without end"),
            "Change that script so it doesn't run itself through axle.",
        )),
        None => Ok(inherited),
    }
}

pub(crate) fn launcher(workspace: &Workspace, plan: &Plan) -> Result<Launcher, Failed> {
    if plan.tasks.iter().all(|task| task.config.command.is_some()) {
        Ok(Launcher::named(workspace.package_manager))
    } else {
        Launcher::find(workspace.package_manager).map_err(Failed::from)
    }
}

pub(crate) struct Launch {
    pub(crate) launcher: Launcher,
    pub(crate) inherited: Vec<String>,
    pub(crate) arguments: Vec<String>,
    pub(crate) batchers: BTreeMap<String, Arc<dyn Batcher>>,
}

pub(crate) fn run_options(
    workspace: &Workspace,
    plan: &Plan,
    chosen: &Chosen,
    prepared: &mut Prepared,
    launch: Launch,
) -> (Options, Arc<Hook>) {
    let check_inputs = check_inputs(chosen, workspace, plan, prepared);
    let hook = Arc::new(Hook::new(&workspace.root, prepared.cache.take(), prepared));
    let options = Options {
        root: workspace.root.clone(),
        launcher: launch.launcher,
        concurrency: chosen.concurrency,
        continue_mode: chosen.continue_mode,
        arguments: launch.arguments,
        environment: colours(),
        strict_environment: prepared.environments.take(),
        cache: Some(Arc::<Hook>::clone(&hook)),
        check_inputs,
        reads: prepared
            .footprints
            .clone()
            .map(|footprints| footprints as Arc<dyn axle_run::Reads>),
        terminal: None,
        inherited_tasks: launch.inherited,
        batchers: launch.batchers,
    };
    (options, hook)
}

fn check_inputs(
    chosen: &Chosen,
    workspace: &Workspace,
    plan: &Plan,
    prepared: &Prepared,
) -> Option<axle_run::CheckInputs> {
    (chosen.check_inputs != CheckInputs::Off).then(|| axle_run::CheckInputs {
        fail: chosen.check_inputs == CheckInputs::Error,
        sandbox: chosen.check_inputs_with == CheckInputsWith::Sandbox,
        inputs: Arc::new(Declared::new(workspace, plan, &prepared.tasks)),
    })
}

fn outcomes(names: &[String], finished: &[Option<(Status, Duration)>]) -> Vec<Outcome> {
    names
        .iter()
        .zip(finished)
        .filter_map(|(task, finished)| {
            let (status, duration) = (*finished)?;
            Some(Outcome {
                task: task.clone(),
                status: status.as_str().to_owned(),
                duration_ms: u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
            })
        })
        .collect()
}

pub(crate) const fn ended(summary: &Summary) -> &'static str {
    if summary.interrupted {
        "stopped"
    } else if summary.failed > 0 {
        "failed"
    } else {
        "passed"
    }
}

fn listen() -> Result<(Sender<Control>, Receiver<Control>), Failed> {
    let (stop, controls) = mpsc::channel();
    let interrupt = stop.clone();
    on_interrupt(move || {
        let _ = interrupt.send(Control::Stop);
    })?;
    Ok((stop, controls))
}

pub(crate) fn on_interrupt(mut handler: impl FnMut() + Send + 'static) -> Result<(), Failed> {
    let mut pressed = false;
    ctrlc::set_handler(move || {
        if !std::mem::replace(&mut pressed, true) {
            axle_ui::shutting_down();
        }
        handler();
    })
    .map_err(|error| {
        Failed::new(
            "ctrl-c-not-available",
            &format!("Axle couldn't listen for Ctrl+C: {error}"),
            "Run axle again.",
        )
    })
}

fn shows_ui(chosen: &Chosen, options: &RunOptions, plan: &Plan) -> bool {
    let worth_it = plan.tasks.len() > 1
        || plan
            .tasks
            .iter()
            .any(|task| task.kind == TaskKind::LongRunning || task.config.interactive());
    chosen.ui == Ui::Tui
        && !options.json
        && !options.build.distributed
        && chosen.output_logs != OutputLogs::None
        && io::stdout().is_terminal()
        && !settings::in_ci()
        && worth_it
}

fn shown(plan: &Plan) -> Vec<Shown> {
    plan.tasks
        .iter()
        .map(|task| Shown {
            name: task.id.to_string(),
            description: task.config.description().map(str::to_owned),
            persistent: task.kind == TaskKind::LongRunning,
            interactive: task.config.interactive(),
        })
        .collect()
}

pub(crate) fn rerun(options: &RunOptions, task: &str) -> String {
    if options.exec.is_empty() {
        axle_ui::rerun_hint(task)
    } else {
        "Run the command in that package's folder to see it by itself.".to_owned()
    }
}

fn hint<'a>(
    options: &'a RunOptions,
    mentioned: &'a [Vec<String>],
    names: &'a [String],
) -> impl Fn(&str) -> String + 'a {
    let names: HashMap<&str, usize> = names
        .iter()
        .enumerate()
        .map(|(place, name)| (name.as_str(), place))
        .collect();
    move |task| {
        let rerun = rerun(options, task);
        let found = names
            .get(task)
            .and_then(|place| mentioned.get(*place))
            .filter(|found| !found.is_empty());
        let Some(found) = found else {
            return rerun;
        };
        let list = if found.len() == 1 {
            "if it needs it, list it"
        } else {
            "list the ones it needs"
        };
        format!(
            "{rerun} Its output names {}, which strict mode left out; {list} under env in axle.toml.",
            joined_or(found, "")
        )
    }
}

pub(crate) fn log_file(path: &Path) -> Result<LogFile, Failed> {
    LogFile::create(path).map_err(|error| log_failed(path, &error))
}

pub(crate) fn log_failed(path: &Path, error: &io::Error) -> Failed {
    Failed::new(
        "log-file-not-written",
        &format!("couldn't write the log to {}: {error}", path.display()),
        "Check that the folder exists and that you can write to it.",
    )
}

fn written<'a>(options: &'a RunOptions, finish: &'a Finish<'_>) -> impl Iterator<Item = &'a Path> {
    [
        options.records.profile.as_deref(),
        finish.chosen.log_file.as_deref(),
    ]
    .into_iter()
    .flatten()
}

fn kept(written: &Path) {
    if let Some(folder) = written.parent()
        && folder.ends_with(crate::page::FOLDER)
    {
        let _ = std::fs::create_dir_all(folder);
    }
}

fn counted_as_input(root: &Path, written: &Path) -> Option<Notice> {
    let path = axle_engine::checking::counted(root, written)?;
    Some(Notice::new(
        "run-file-is-an-input",
        &format!(
            "{path} is in the repository and Git doesn't ignore it, so tasks count it as an input and miss the cache on the next run"
        ),
        format!(
            "Write it under {}, or outside the repository, or add it to .gitignore.",
            crate::page::FOLDER
        ),
    ))
}

struct Finish<'a> {
    tasks: &'a [Planned],
    left_out: Option<&'a [Vec<String>]>,
    hook: &'a Hook,
    chosen: &'a Chosen,
    after: &'a [String],
    ui: Option<(Vec<Shown>, Size)>,
    stop: Sender<Control>,
    proxy: Option<axle_proxy::Proxy>,
    names: &'a [String],
    build: Option<builds::Build>,
}

pub(crate) fn warn(json: bool, notice: &Notice) {
    if json {
        axle_ui::line(&numbered(
            1,
            &Event::Warning {
                task: None,
                code: notice.code,
                message: notice.message.clone(),
                hint: notice.hint.clone(),
            },
        ));
    } else {
        axle_ui::warning(&notice.message, &notice.hint);
    }
}

fn summarize(
    workspace: &Workspace,
    options: &RunOptions,
    report: &serde_json::Value,
) -> Option<String> {
    match report::write(workspace, report) {
        Ok(name) => {
            if !options.json {
                axle_ui::line(&format!(
                    "Wrote a report of the run to {name}.json, and a page that shows it to {name}.html."
                ));
            }
            Some(format!("{name}.json"))
        }
        Err(failed) => {
            warn(options.json, &failed.into());
            None
        }
    }
}

fn recorded(
    workspace: &Workspace,
    plan: &Plan,
    options: &RunOptions,
    finish: &Finish<'_>,
    reporter: &Reporter,
    failed: bool,
) -> Option<String> {
    let sent = finish.chosen.reports.as_ref();
    let report = (options.records.summarize || sent.is_some())
        .then(|| report::built(plan, finish.tasks, &reporter.ran, &title(options)));
    let written = report
        .as_ref()
        .filter(|_| options.records.summarize)
        .and_then(|report| summarize(workspace, options, report));
    if let (Some(report), Some(remote)) = (&report, sent) {
        let build = finish.build.as_ref().map(builds::Build::id);
        match report::send(workspace, report, remote, build) {
            Ok(received) => report::received(&received, options.json),
            Err(notice) => warn(options.json, &notice),
        }
    }
    if let Some(notice) =
        crate::telemetry::send(plan, finish.tasks, &reporter.ran, &title(options), failed)
    {
        warn(options.json, &notice);
    }
    written
}

fn execute(
    workspace: &Workspace,
    plan: &Plan,
    options: &RunOptions,
    run_options: Options,
    controls: &Receiver<Control>,
    finish: &Finish<'_>,
    plugins: Running,
) -> Result<ExitCode, Failed> {
    written(options, finish).for_each(kept);
    let profile = match &options.records.profile {
        Some(path) => {
            let file = File::create(path).map_err(|error| profile_failed(path, &error))?;
            Some((path, file))
        }
        None => None,
    };
    let log = finish
        .chosen
        .log_file
        .as_deref()
        .map(log_file)
        .transpose()?;
    written(options, finish)
        .filter_map(|file| counted_as_input(&workspace.root, file))
        .for_each(|notice| warn(options.json, &notice));
    if !options.json {
        let at_once = finish.build.is_none().then_some(run_options.concurrency);
        axle_ui::line(&format!("{}\n", header(workspace, plan, at_once)));
    }
    let names = finish.names;
    let report = report(options, finish, names);
    let run_options = Options {
        terminal: finish
            .ui
            .as_ref()
            .filter(|_| matches!(report, Report::Tui(_)))
            .map(|(_, size)| *size),
        ..run_options
    };
    let mut reporter = Reporter {
        report,
        plugins,
        profile: profile.as_ref().map(|_| Profile::default()),
        log: log.as_ref().map(|log| log.run(names, run_options.terminal)),
        ran: Ran::new(
            plan.tasks.len(),
            finish.chosen.logs && finish.chosen.reports.is_some(),
        ),
        mentioned: Mentioned::new(finish.left_out),
    };
    let summary = match &finish.build {
        Some(build) => build.run(plan, controls, &mut reporter)?,
        None => axle_run::run(plan, &run_options, controls, &mut reporter),
    };
    reporter.idle();
    let printer = RunPrinter::new(names, LogOrder::Grouped, OutputLogs::Full);
    if let Report::Tui(tui) = std::mem::replace(&mut reporter.report, Report::Text(printer)) {
        closed(tui, &mut reporter.report);
    }
    for notice in cache_notices(workspace, finish) {
        warn(options.json, &notice);
    }
    let hint = hint(options, &reporter.mentioned.found, names);
    if !options.json {
        axle_ui::run_summary(&summary, &hint);
    }
    if let Some(log) = &log {
        log.summary(&summary, &hint);
    }
    let written = recorded(
        workspace,
        plan,
        options,
        finish,
        &reporter,
        summary.exit_code() != 0,
    );
    let status = ended(&summary);
    let outcomes = outcomes(names, &reporter.ran.finished);
    let notices = std::mem::take(&mut reporter.plugins)
        .finish(names, status, &outcomes)
        .into_iter()
        .chain(hooks::after(
            &workspace.root,
            finish.after,
            options.json,
            status,
            written.as_deref(),
        ));
    for notice in notices {
        warn(options.json, &notice);
    }
    let mut code = summary.exit_code();
    let unsaved = saved(
        reporter.profile.zip(profile),
        log.zip(finish.chosen.log_file.as_deref()),
    );
    for failed in unsaved {
        error(options.json, &failed);
        code = if code == 0 { 1 } else { code };
    }
    match u8::try_from(code) {
        Ok(code) => Ok(ExitCode::from(code)),
        Err(_) => std::process::exit(code),
    }
}

fn saved(
    profile: Option<(Profile, (&PathBuf, File))>,
    log: Option<(LogFile, &Path)>,
) -> Vec<Failed> {
    let profiled = profile.and_then(|(recorded, (path, file))| {
        recorded
            .write(file)
            .err()
            .map(|reason| profile_failed(path, &reason))
    });
    let logged =
        log.and_then(|(log, path)| log.finish().err().map(|reason| log_failed(path, &reason)));
    profiled.into_iter().chain(logged).collect()
}

fn cache_notices(workspace: &Workspace, finish: &Finish<'_>) -> Vec<Notice> {
    let mut notices = finish.hook.finish();
    notices.extend(
        finish
            .hook
            .footprints()
            .zip(finish.chosen.caching.remote.as_ref())
            .and_then(|(recorded, remote)| footprints::send(workspace, recorded, remote)),
    );
    notices.extend(
        finish
            .hook
            .cache()
            .and_then(|cache| caching::evict(cache, finish.chosen.caching.limits)),
    );
    notices
}

pub(crate) fn colours() -> Vec<(String, String)> {
    if axle_ui::coloured() && env::var_os("FORCE_COLOR").is_none() {
        vec![("FORCE_COLOR".to_owned(), "1".to_owned())]
    } else {
        Vec::new()
    }
}

pub(crate) fn header(
    workspace: &Workspace,
    plan: &Plan,
    concurrency: Option<NonZeroUsize>,
) -> String {
    let mut packages: HashSet<&str> = plan
        .tasks
        .iter()
        .map(|task| task.id.package.as_str())
        .collect();
    let root = packages.remove(ROOT);
    let place = match (packages.len(), root) {
        (0, _) => "the root".to_owned(),
        (count, false) => counted(count, "package"),
        (count, true) => format!("{} and the root", counted(count, "package")),
    };
    let mut scripts: Vec<String> = plan
        .tasks
        .iter()
        .map(|task| match &task.config.command {
            Some(command) if command.from == Source::Flag(EXEC) => [command.value.as_str()]
                .into_iter()
                .chain(task.config.arguments().iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" "),
            _ => task.id.script.clone(),
        })
        .collect();
    scripts.sort_unstable();
    scripts.dedup();
    let at_once = match concurrency {
        Some(concurrency) if plan.tasks.len() > 1 => {
            format!(", up to {} at once", counted(concurrency.get(), "task"))
        }
        Some(_) => String::new(),
        None => ", on the build's agents".to_owned(),
    };
    let through = if plan.tasks.iter().any(|task| task.config.command.is_none()) {
        format!(" with {}", workspace.package_manager)
    } else {
        String::new()
    };
    format!(
        "Running {} in {place}{through}{at_once}.",
        scripts.join(", ")
    )
}

fn dry(
    workspace: &Workspace,
    plan: &Plan,
    options: &RunOptions,
    concurrency: NonZeroUsize,
    format: DryFormat,
    prepared: &Prepared,
) {
    if matches!(format, DryFormat::Json) {
        let report = rehearsal(workspace, plan, &options.arguments, concurrency, prepared);
        axle_ui::line(&format!("{report:#}"));
        return;
    }
    axle_ui::line(&format!(
        "Axle would run {BOLD}{}{BOLD:#} with {}, up to {} at once.",
        counted(plan.tasks.len(), "task"),
        workspace.package_manager,
        concurrency
    ));
    let commands = commands(workspace, plan, &options.arguments);
    for ((task, command), (hash, cache)) in plan.tasks.iter().zip(&commands).zip(cached(prepared)) {
        let waits_for = joined_or(&plan.names_before(task), "nothing");
        let late = cache == "after-dependencies";
        let hash =
            hash.unwrap_or_else(|| if late { "after dependencies" } else { "none" }.to_owned());
        let cache = cache.replace('-', " ");
        let selection = task
            .selection
            .as_ref()
            .map_or_else(String::new, |selection| {
                format!(
                    "\n  {DIM}Tests:{DIM:#}      {}",
                    crate::affected::described(selection)
                )
            });
        axle_ui::line(&format!(
            "\n{BOLD}{}{BOLD:#}\n  {DIM}Folder:{DIM:#}     {}\n  {DIM}Command:{DIM:#}    {}{selection}\n  {DIM}Waits for:{DIM:#}  {waits_for}\n  {DIM}Hash:{DIM:#}       {hash}\n  {DIM}Cache:{DIM:#}      {cache}",
            task.id,
            task.folder,
            command.join(" ")
        ));
    }
}

pub(crate) fn rehearsal(
    workspace: &Workspace,
    plan: &Plan,
    arguments: &[String],
    concurrency: NonZeroUsize,
    prepared: &Prepared,
) -> serde_json::Value {
    let tasks: Vec<serde_json::Value> = axle_query::planned(plan)
        .into_iter()
        .zip(commands(workspace, plan, arguments))
        .zip(cached(prepared))
        .zip(&plan.tasks)
        .map(|(((planned, command), (hash, cache)), task)| {
            let mut entry = json!(Rehearsed {
                last_run: last_run(workspace, prepared, &planned.task),
                planned,
                command,
                hash,
                cache,
            });
            if let Some(selection) = &task.selection {
                entry["selection"] = crate::affected::selection_json(selection);
            }
            entry
        })
        .collect();
    json!({
        "formatVersion": crate::FORMAT_VERSION,
        "packageManager": workspace.package_manager,
        "concurrency": concurrency,
        "tasks": tasks,
    })
}

fn commands(workspace: &Workspace, plan: &Plan, arguments: &[String]) -> Vec<Vec<String>> {
    let launcher = Launcher::named(workspace.package_manager);
    plan.tasks
        .iter()
        .map(|task| {
            let mut extra = task.config.arguments().to_vec();
            if task.requested {
                extra.extend_from_slice(arguments);
            }
            match &task.config.command {
                Some(line) => [vec![line.value.clone()], extra].concat(),
                None => [
                    vec![launcher.program.display().to_string()],
                    launcher.arguments(&task.id.script, &extra),
                ]
                .concat(),
            }
        })
        .collect()
}

fn cached(prepared: &Prepared) -> Vec<(Option<String>, &'static str)> {
    (0..prepared.tasks.len())
        .map(|place| {
            let hash = prepared.tasks[place].hash().map(ToString::to_string);
            (hash, caching::status(prepared, place))
        })
        .collect()
}

fn last_run(workspace: &Workspace, prepared: &Prepared, task: &str) -> Option<LastRun> {
    let ran = prepared.cache.as_ref()?.last_ran(&workspace.root, task)?;
    let at = ran.at.duration_since(UNIX_EPOCH).ok()?.as_millis();
    Some(LastRun {
        at: u64::try_from(at).unwrap_or(u64::MAX),
        duration_ms: ran.meta.duration_ms,
        hash: ran.meta.hash.to_string(),
    })
}

pub(crate) fn numbered(run: u32, event: &Event) -> String {
    serde_json::to_string(&Numbered { run, event }).expect("an event always serializes to JSON")
}
