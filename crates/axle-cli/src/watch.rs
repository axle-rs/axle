use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use axle_cache::Limits;
use axle_engine::Failed;
use axle_engine::caching::{self, Hook, Prepared};
use axle_engine::hooks;
use axle_engine::plugins::{self, Outcome, Running};
use axle_engine::watching::{self, Selection};
use axle_filewatch::Changes;
use axle_repository::Workspace;
use axle_run::{Batcher, Control, Event, Notice, Numbered, Status, Summary};
use axle_task_graph::{Plan, TaskKind};
use axle_ui::{DIM, LogFile, Output, RunLog, RunPrinter};

use crate::arguments::RunOptions;
use crate::output::counted;
use crate::repository::{self, Plugins};
use crate::run::{self, Launch};
use crate::settings::{self, Chosen};

const SHOWN_FILES: usize = 3;

enum Signal {
    Changed(Changes),
    Settled(u32),
    Finished(u32, Summary),
    Stop,
}

#[derive(Default)]
struct Shared {
    selection: Selection,
    plugins: Running,
    outcomes: BTreeMap<String, Outcome>,
}

fn locked(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

enum Report {
    Json(Output),
    Text(RunPrinter),
}

struct Observer {
    run: u32,
    names: Vec<String>,
    persistent: Vec<bool>,
    left: usize,
    hook: Arc<Hook>,
    shared: Arc<Mutex<Shared>>,
    signals: Sender<Signal>,
    report: Report,
    log: Option<RunLog>,
}

impl Observer {
    fn ended(&mut self, place: usize, status: Status, duration: Option<Duration>) {
        if self.persistent[place] {
            return;
        }
        let name = &self.names[place];
        {
            let mut shared = locked(&self.shared);
            let hash = self.hook.tasks()[place].hash();
            shared.selection.record(name, status, hash);
            if let Some(duration) = duration {
                shared.outcomes.insert(
                    name.clone(),
                    Outcome {
                        task: name.clone(),
                        status: status.as_str().to_owned(),
                        duration_ms: u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
                    },
                );
            }
        }
        self.left = self.left.saturating_sub(1);
        if self.left == 0 {
            let _ = self.signals.send(Signal::Settled(self.run));
        }
    }
}

impl axle_run::Observer for Observer {
    fn event(&mut self, event: &Event) {
        if let Some(log) = &mut self.log {
            log.event(event);
        }
        match event {
            Event::RunStarted { .. } if self.left == 0 => {
                let _ = self.signals.send(Signal::Settled(self.run));
            }
            Event::TaskFinished {
                place,
                status,
                duration,
                ..
            } => self.ended(*place, *status, Some(*duration)),
            Event::TaskSkipped { place, .. } => self.ended(*place, Status::Stopped, None),
            _ => {}
        }
        locked(&self.shared).plugins.event(&Numbered {
            run: self.run,
            event,
        });
        match &mut self.report {
            Report::Json(output) => {
                output.write(&[run::numbered(self.run, event).as_bytes(), b"\n"]);
            }
            Report::Text(printer) => printer.print(event),
        }
    }

    fn idle(&mut self) {
        if let Some(log) = &self.log {
            log.flush();
        }
        match &mut self.report {
            Report::Json(output) => output.flush(),
            Report::Text(printer) => printer.flush(),
        }
    }
}

enum Next {
    Run(Round),
    Restarted(Vec<String>),
}

struct Round {
    run: u32,
    names: Vec<String>,
    files: Vec<String>,
    restarts: Vec<String>,
    stopping: bool,
    busy: bool,
    controls: Sender<Control>,
    thread: JoinHandle<()>,
}

impl Round {
    fn stop(&mut self, control: Control) {
        if !self.stopping {
            self.stopping = true;
            let _ = self.controls.send(control);
        }
    }

    fn join(self) {
        let _ = self.thread.join();
    }
}

struct Session<'a> {
    options: &'a RunOptions,
    json: bool,
    batchers: BTreeMap<String, Arc<dyn Batcher>>,
    shared: Arc<Mutex<Shared>>,
    signals: Sender<Signal>,
    notices: Vec<Notice>,
    run: u32,
    first: Option<Round>,
    current: Option<Round>,
    pending: Option<BTreeSet<String>>,
    unfinished: Vec<String>,
    status: &'static str,
    log: Option<LogFile>,
}

pub(crate) fn run(options: &RunOptions) -> ExitCode {
    match watch(options) {
        Ok(code) => code,
        Err(failed) => {
            run::error(options.json, &failed);
            ExitCode::FAILURE
        }
    }
}

fn watch(options: &RunOptions) -> Result<ExitCode, Failed> {
    let json = options.json;
    let (workspace, config, notices) = repository::loaded(Plugins::Required)?;
    for notice in &notices {
        run::warn(json, notice);
    }
    let (signals, received) = mpsc::channel();
    let interrupt = signals.clone();
    run::on_interrupt(move || {
        let _ = interrupt.send(Signal::Stop);
    })?;
    let (_watcher, changes) = axle_filewatch::watch(&workspace.root, &config.watch.ignore)
        .map_err(|error| Failed::new(error.code(), &error, error.hint()))?;
    let forward = signals.clone();
    thread::spawn(move || {
        for batch in changes {
            if forward.send(Signal::Changed(batch)).is_err() {
                return;
            }
        }
    });
    let mut session = Session {
        options,
        json,
        batchers: plugins::batchers(&workspace.root, &config)?,
        shared: Arc::new(Mutex::new(Shared::default())),
        signals,
        notices,
        run: 0,
        first: None,
        current: None,
        pending: None,
        unfinished: Vec::new(),
        status: "stopped",
        log: None,
    };
    let (request, plan) = run::planned(options, &workspace, &config, json, None)?;
    let chosen = settings::run(options, &config)?;
    session.log = chosen.log_file.as_deref().map(run::log_file).transpose()?;
    let prepared = caching::prepare(
        &workspace,
        &config,
        &plan,
        &request,
        &options.arguments,
        &chosen.caching,
    )?;
    for notice in &prepared.warnings {
        run::warn(json, notice);
    }
    let names: Vec<String> = plan.tasks.iter().map(|task| task.id.to_string()).collect();
    let mut running = plugins::start(&workspace.root, &config)?;
    if let Err(hooks::Failure { failed, code }) =
        hooks::before(&workspace.root, &config.hooks.before, json)
    {
        run::error(json, &failed);
        return Ok(ExitCode::from(code));
    }
    running.before(&names)?;
    let _proxy = crate::proxy::start(&config.proxy, &plan, json);
    locked(&session.shared).plugins = running;
    if let Err(failed) = session.begin(&workspace, plan, prepared, &chosen) {
        run::error(json, &failed);
        session.status = "failed";
        session.waiting();
    }
    while let Ok(signal) = received.recv() {
        match signal {
            Signal::Changed(changes) => session.changed(changes),
            Signal::Settled(run) => session.settled(run),
            Signal::Finished(run, summary) => session.finished(run, &summary),
            Signal::Stop => break,
        }
    }
    let status = session.end(&received);
    let (plugins, outcomes) = {
        let mut shared = locked(&session.shared);
        let outcomes: Vec<Outcome> = std::mem::take(&mut shared.outcomes).into_values().collect();
        (std::mem::take(&mut shared.plugins), outcomes)
    };
    for notice in plugins.finish(&names, status, &outcomes) {
        run::warn(json, &notice);
    }
    for notice in hooks::after(&workspace.root, &config.hooks.after, json, status, None) {
        run::warn(json, &notice);
    }
    if let (Some(log), Some(path)) = (&session.log, &chosen.log_file)
        && let Err(reason) = log.finish()
    {
        run::error(json, &run::log_failed(path, &reason));
        return Ok(ExitCode::FAILURE);
    }
    Ok(ExitCode::SUCCESS)
}

impl Session<'_> {
    fn begin(
        &mut self,
        workspace: &Workspace,
        plan: Plan,
        prepared: Prepared,
        chosen: &Chosen,
    ) -> Result<(), Failed> {
        if !self.json {
            axle_ui::line(&format!(
                "{}\n",
                run::header(workspace, &plan, Some(chosen.concurrency))
            ));
        }
        let persistent = plan
            .tasks
            .iter()
            .any(|task| task.kind == TaskKind::LongRunning);
        let round = self.launch(workspace, plan, prepared, chosen, None)?;
        if persistent {
            self.first = Some(round);
        } else {
            self.current = Some(round);
        }
        Ok(())
    }

    fn launch(
        &mut self,
        workspace: &Workspace,
        plan: Plan,
        mut prepared: Prepared,
        chosen: &Chosen,
        files: Option<Vec<String>>,
    ) -> Result<Round, Failed> {
        let inherited = run::inherited(workspace, &plan)?;
        let launcher = run::launcher(workspace, &plan)?;
        if let Some(files) = &files {
            self.announce(files);
        }
        let launch = Launch {
            launcher,
            inherited,
            arguments: self.options.arguments.clone(),
            batchers: self.batchers.clone(),
        };
        let (options, hook) = run::run_options(workspace, &plan, chosen, &mut prepared, launch);
        let names: Vec<String> = plan.tasks.iter().map(|task| task.id.to_string()).collect();
        let persistent: Vec<bool> = plan
            .tasks
            .iter()
            .map(|task| task.kind == TaskKind::LongRunning)
            .collect();
        self.run += 1;
        let run = self.run;
        let report = if self.json {
            Report::Json(Output::default())
        } else {
            Report::Text(RunPrinter::new(
                &names,
                chosen.log_order,
                chosen.output_logs,
            ))
        };
        let mut observer = Observer {
            run,
            names: names.clone(),
            left: persistent.iter().filter(|persistent| !**persistent).count(),
            persistent,
            hook: Arc::clone(&hook),
            shared: Arc::clone(&self.shared),
            signals: self.signals.clone(),
            report,
            log: self.log.as_ref().map(|log| log.run(&names, None)),
        };
        let (controls, received) = mpsc::channel();
        let signals = self.signals.clone();
        let (json, limits) = (self.json, chosen.caching.limits);
        let thread = thread::spawn(move || {
            let summary = axle_run::run(&plan, &options, &received, &mut observer);
            axle_run::Observer::idle(&mut observer);
            if !summary.interrupted {
                finished(&hook, limits, json);
            }
            let _ = signals.send(Signal::Finished(run, summary));
        });
        Ok(Round {
            run,
            names,
            files: files.unwrap_or_default(),
            restarts: Vec::new(),
            stopping: false,
            busy: true,
            controls,
            thread,
        })
    }

    fn changed(&mut self, changes: Changes) {
        self.pending
            .get_or_insert_with(BTreeSet::new)
            .extend(changes.files);
        self.next();
    }

    fn next(&mut self) {
        if self.pending.is_none() {
            return;
        }
        if let Some(round) = &mut self.current {
            round.stop(Control::Cancel);
            return;
        }
        if self.first.as_ref().is_some_and(|first| first.busy) {
            return;
        }
        let mut files: BTreeSet<String> =
            std::mem::take(&mut self.unfinished).into_iter().collect();
        files.extend(self.pending.take().unwrap_or_default());
        let files: Vec<String> = files.into_iter().collect();
        match self.again(&files) {
            Ok(Next::Run(round)) => self.current = Some(round),
            Ok(Next::Restarted(tasks)) => {
                if !self.json {
                    let done = if tasks.is_empty() {
                        "nothing to run".to_owned()
                    } else {
                        format!("restarting {}", tasks.join(", "))
                    };
                    axle_ui::line(&format!("{DIM}{}: {done}.{DIM:#}", changed(&files)));
                }
            }
            Err(failed) => {
                run::error(self.json, &failed);
                self.unfinished = files;
                self.waiting();
            }
        }
    }

    fn again(&mut self, files: &[String]) -> Result<Next, Failed> {
        let (workspace, config, notices) = repository::loaded(Plugins::Required)?;
        if notices != self.notices {
            for notice in &notices {
                run::warn(self.json, notice);
            }
            self.notices = notices;
        }
        let (request, mut plan) =
            run::planned(self.options, &workspace, &config, self.json, Some(files))?;
        let chosen = settings::run(self.options, &config)?;
        let prepared = caching::prepare(
            &workspace,
            &config,
            &plan,
            &request,
            &self.options.arguments,
            &chosen.caching,
        )?;
        for notice in &prepared.warnings {
            run::warn(self.json, notice);
        }
        let selected = if self.options.exec.is_empty() {
            locked(&self.shared)
                .selection
                .choose(&plan, &prepared, &workspace.root, files)?
        } else {
            watching::Chosen {
                tasks: watching::affected(&workspace, &config, &mut plan, files),
                restart: Vec::new(),
            }
        };
        if !selected.runs() {
            let restarted = self.restart(&selected.restart);
            return Ok(Next::Restarted(restarted));
        }
        let (plan, prepared) = watching::narrow(plan, prepared, &selected.tasks);
        let mut round = self.launch(&workspace, plan, prepared, &chosen, Some(files.to_vec()))?;
        round.restarts = selected.restart;
        Ok(Next::Run(round))
    }

    fn announce(&self, files: &[String]) {
        let event = Event::WatchChange {
            files: files.to_vec(),
        };
        let run = self.run + 1;
        locked(&self.shared)
            .plugins
            .event(&Numbered { run, event: &event });
        if self.json {
            axle_ui::line(&run::numbered(run, &event));
        } else {
            axle_ui::line(&format!("\n{}", changed(files)));
        }
    }

    fn restart(&self, tasks: &[String]) -> Vec<String> {
        let Some(first) = &self.first else {
            return Vec::new();
        };
        tasks
            .iter()
            .filter(|task| {
                first
                    .names
                    .iter()
                    .position(|name| name == *task)
                    .is_some_and(|place| first.controls.send(Control::Restart(place)).is_ok())
            })
            .cloned()
            .collect()
    }

    fn settled(&mut self, run: u32) {
        let Some(first) = self.first.as_mut().filter(|first| first.run == run) else {
            return;
        };
        first.busy = false;
        if self.pending.is_some() {
            self.next();
        } else {
            self.waiting();
        }
    }

    fn finished(&mut self, run: u32, summary: &Summary) {
        let mut restarted = Vec::new();
        if let Some(mut round) = self.current.take_if(|round| round.run == run) {
            self.status = run::ended(summary);
            if summary.interrupted {
                self.unfinished = std::mem::take(&mut round.files);
            } else {
                restarted = self.restart(&round.restarts);
            }
            round.join();
        } else if let Some(round) = self.first.take_if(|round| round.run == run) {
            self.status = run::ended(summary);
            round.join();
        } else {
            return;
        }
        let hint = |task: &str| run::rerun(self.options, task);
        if let Some(log) = self.log.as_ref().filter(|_| !summary.interrupted) {
            log.summary(summary, &hint);
        }
        if !self.json && !summary.interrupted {
            axle_ui::run_summary(summary, &hint);
            if !restarted.is_empty() {
                axle_ui::line(&format!("{DIM}Restarting {}.{DIM:#}", restarted.join(", ")));
            }
        }
        if self.pending.is_some() {
            self.next();
        } else {
            self.waiting();
        }
    }

    fn waiting(&self) {
        if !self.json && self.current.is_none() {
            axle_ui::line(&format!(
                "\n{DIM}Waiting for changes. Press Ctrl+C to stop.{DIM:#}"
            ));
        }
    }

    fn end(&mut self, received: &Receiver<Signal>) -> &'static str {
        let mut rounds: Vec<Round> = [self.current.take(), self.first.take()]
            .into_iter()
            .flatten()
            .collect();
        for round in &mut rounds {
            round.stop(Control::Stop);
        }
        while !rounds.is_empty() {
            match received.recv() {
                Ok(Signal::Finished(run, _)) => {
                    if let Some(place) = rounds.iter().position(|round| round.run == run) {
                        rounds.swap_remove(place).join();
                    }
                }
                Ok(Signal::Stop) => {
                    for round in &rounds {
                        let _ = round.controls.send(Control::Stop);
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        self.status
    }
}

fn changed(files: &[String]) -> String {
    match files {
        [] => "Files changed".to_owned(),
        _ if files.len() <= SHOWN_FILES => format!("Changed {}", files.join(", ")),
        _ => format!(
            "Changed {} and {}",
            files[..SHOWN_FILES].join(", "),
            counted(files.len() - SHOWN_FILES, "more file")
        ),
    }
}

fn finished(hook: &Hook, limits: Limits, json: bool) {
    for notice in hook.finish() {
        run::warn(json, &notice);
    }
    if let Some(notice) = hook.cache().and_then(|cache| caching::evict(cache, limits)) {
        run::warn(json, &notice);
    }
}
