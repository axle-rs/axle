use std::collections::{BTreeSet, HashSet};
use std::process::Command;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use axle_config::Timeout;
use axle_task_graph::{Plan, TaskKind};

use super::batch::{self, Job, Member};
use super::cache::{Cache, Notice};
use super::check::{self, Again, CheckInputs, Reads};
use super::event::{InputProblem, Skipped};
use super::launcher;
use super::process::{self, INTERRUPTED, KILLED, Log, Lookup, Message, RUNNING, TERMINATED, Way};
use super::ready::Watch;
use super::terminal::{Console, Size};
use super::{
    Continue, Event, Failure, Observer, Options, PROTOCOL, ROOT_VARIABLE, Status, Summary,
    TASKS_VARIABLE,
};

const PATIENCE: Duration = Duration::from_secs(5);
const SECOND_INTERRUPT: Duration = Duration::from_millis(500);
const QUEUED_LINES: usize = 4096;

struct Scheduler<'a, 'b> {
    plan: &'a Plan,
    options: &'a Options,
    controls: &'a Receiver<Control>,
    observer: &'b mut dyn Observer,
    started: Instant,
    names: Vec<String>,
    waiting: Vec<usize>,
    dependents: Vec<Vec<usize>>,
    ready: BTreeSet<usize>,
    running: Vec<bool>,
    active: usize,
    scripts: usize,
    slots: usize,
    alone: Option<usize>,
    began: Vec<Option<Duration>>,
    skipped: Vec<bool>,
    released: Vec<bool>,
    ended: Vec<bool>,
    passed: usize,
    cached: usize,
    saved: Duration,
    failures: Vec<Failure>,
    busy: HashSet<String>,
    holding: Vec<bool>,
    stops: Vec<Arc<AtomicU8>>,
    consoles: Vec<Arc<Console>>,
    restarting: Vec<bool>,
    group: Vec<Option<usize>>,
    left: Vec<usize>,
    stopping: Option<Instant>,
    interrupted: Option<Instant>,
    patient: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    Stop,
    Cancel,
    Restart(usize),
    Input(usize, Vec<u8>),
    Resize(Size),
}

pub fn run(
    plan: &Plan,
    options: &Options,
    controls: &Receiver<Control>,
    observer: &mut dyn Observer,
) -> Summary {
    let count = plan.tasks.len();
    let dependents = axle_task_graph::dependents(plan.tasks.iter().map(|task| &task.waits_for));
    let waiting: Vec<usize> = plan.tasks.iter().map(|task| task.waits_for.len()).collect();
    let scheduler = Scheduler {
        plan,
        options,
        controls,
        observer,
        started: Instant::now(),
        names: plan.tasks.iter().map(|task| task.id.to_string()).collect(),
        ready: (0..count).filter(|place| waiting[*place] == 0).collect(),
        waiting,
        dependents,
        running: vec![false; count],
        active: 0,
        scripts: 0,
        slots: options.concurrency.get(),
        alone: None,
        began: vec![None; count],
        skipped: vec![false; count],
        released: vec![false; count],
        ended: vec![false; count],
        passed: 0,
        cached: 0,
        saved: Duration::ZERO,
        failures: Vec::new(),
        busy: HashSet::new(),
        holding: vec![false; count],
        stops: (0..count)
            .map(|_| Arc::new(AtomicU8::new(RUNNING)))
            .collect(),
        consoles: options.terminal.map_or_else(Vec::new, |size| {
            (0..count).map(|_| Arc::new(Console::new(size))).collect()
        }),
        restarting: vec![false; count],
        group: vec![None; count],
        left: Vec::new(),
        stopping: None,
        interrupted: None,
        patient: false,
    };
    scheduler.run()
}

impl<'a> Scheduler<'a, '_> {
    fn run(mut self) -> Summary {
        self.observer.event(&Event::RunStarted {
            protocol: PROTOCOL,
            tasks: self.plan.tasks.len(),
            concurrency: self.options.concurrency.get(),
        });
        let (sender, messages) = sync_channel(QUEUED_LINES);
        self.start_ready(&sender);
        while self.active > 0 {
            let message = messages.try_recv().ok().or_else(|| {
                self.observer.idle();
                messages.recv_timeout(Duration::from_millis(50)).ok()
            });
            self.check_stop();
            if let Some(message) = message {
                self.handle(message, &sender);
            }
        }
        for place in 0..self.plan.tasks.len() {
            if self.began[place].is_none() {
                self.observer.event(&Event::TaskSkipped {
                    place,
                    task: self.names[place].clone(),
                    reason: if self.skipped[place] {
                        Skipped::DependencyFailed
                    } else {
                        Skipped::Stopped
                    },
                });
            }
        }
        let summary = Summary {
            passed: self.passed,
            cached: self.cached,
            saved: self.saved,
            failed: self.failures.len(),
            skipped: self.plan.tasks.len() - self.passed - self.failures.len(),
            duration: self.started.elapsed(),
            failures: self.failures,
            interrupted: self.interrupted.is_some(),
        };
        self.observer.event(&Event::RunFinished {
            passed: summary.passed,
            cached: summary.cached,
            failed: summary.failed,
            skipped: summary.skipped,
            duration: summary.duration,
        });
        summary
    }

    fn handle(&mut self, message: Message, sender: &SyncSender<Message>) {
        match message {
            Message::Line {
                place,
                stream,
                line,
            } => self.observer.event(&Event::Output {
                place,
                task: self.names[place].clone(),
                stream,
                line,
            }),
            Message::Hit {
                place,
                saved,
                source,
            } => {
                self.saved += saved;
                let hash = self.hash(place).unwrap_or_default();
                self.observer.event(&Event::CacheHit {
                    place,
                    task: self.names[place].clone(),
                    hash,
                    saved,
                    source,
                });
            }
            Message::Stored { place, remote } => {
                let hash = self.hash(place).unwrap_or_default();
                self.observer.event(&Event::CacheStored {
                    place,
                    task: self.names[place].clone(),
                    hash,
                    remote,
                });
            }
            Message::Ready { place } => {
                self.observer.event(&Event::TaskReady {
                    place,
                    task: self.names[place].clone(),
                });
                self.release(place);
                self.start_ready(sender);
            }
            Message::Undeclared {
                place,
                reason,
                file,
            } => {
                self.observer.event(&Event::InputWarning {
                    place,
                    task: self.names[place].clone(),
                    reason,
                    file,
                });
            }
            Message::Notice { place, notice } => self.observer.event(&Event::Warning {
                task: Some(self.names[place].clone()),
                code: notice.code,
                message: notice.message,
                hint: notice.hint,
            }),
            Message::Finished { place, .. }
                if std::mem::take(&mut self.restarting[place])
                    && self.stopping.is_none()
                    && !self.ended[place] =>
            {
                self.stops[place].store(RUNNING, Ordering::Relaxed);
                self.observer.event(&Event::TaskRestarted {
                    place,
                    task: self.names[place].clone(),
                });
                self.launch(place, sender);
            }
            Message::Finished {
                place,
                exit_code,
                cached,
            } => {
                self.finish(place, exit_code, cached);
                self.start_ready(sender);
                self.wind_down();
            }
        }
    }

    fn start_ready(&mut self, sender: &SyncSender<Message>) {
        if self.stopping.is_some() {
            return;
        }
        for place in self.ready.clone() {
            if self.alone.is_some() {
                return;
            }
            if !self.ready.contains(&place) {
                continue;
            }
            let task = &self.plan.tasks[place];
            let alone = task.config.exclusive()
                || (task.config.interactive() && self.options.terminal.is_none());
            if alone && self.scripts > 0 {
                return;
            }
            let shares_folder = self.shares_folder(place);
            if shares_folder && self.busy.contains(task.folder.as_str()) {
                continue;
            }
            if task.kind == TaskKind::Script {
                if self.slots == 0 {
                    continue;
                }
                self.slots -= 1;
                self.scripts += 1;
            }
            if let Some(plugin) = self.batch_of(place) {
                self.start_batch(plugin, sender);
                continue;
            }
            if shares_folder {
                self.busy.insert(task.folder.as_str().to_owned());
                self.holding[place] = true;
            }
            if alone {
                self.alone = Some(place);
            }
            self.ready.remove(&place);
            self.running[place] = true;
            self.active += 1;
            self.launch(place, sender);
        }
    }

    fn shares_folder(&self, place: usize) -> bool {
        self.options
            .cache
            .as_ref()
            .is_some_and(|cache| cache.exclusive(place))
            || (self.tried(place) && self.plan.tasks[place].config.outputs().is_none())
    }

    fn tried(&self, place: usize) -> bool {
        let task = &self.plan.tasks[place];
        self.options
            .check_inputs
            .as_ref()
            .is_some_and(|check| check.sandbox)
            && task.kind == TaskKind::Script
            && !task.config.interactive()
            && task.config.cache()
            && self.batch_of(place).is_none()
    }

    fn batch_of(&self, place: usize) -> Option<&'a str> {
        let task = &self.plan.tasks[place];
        if task.kind != TaskKind::Script {
            return None;
        }
        task.config
            .batched_by()
            .filter(|plugin| self.options.batchers.contains_key(*plugin))
    }

    fn start_batch(&mut self, plugin: &str, sender: &SyncSender<Message>) {
        let group = self.left.len();
        let mut members = Vec::new();
        for place in self.ready.clone() {
            if self.batch_of(place) != Some(plugin) {
                continue;
            }
            let folder = self.plan.tasks[place].folder.as_str();
            if self.shares_folder(place) {
                if self.busy.contains(folder) {
                    continue;
                }
                self.busy.insert(folder.to_owned());
                self.holding[place] = true;
            }
            self.ready.remove(&place);
            self.running[place] = true;
            self.active += 1;
            self.group[place] = Some(group);
            self.begin(place);
            members.push(Member {
                place,
                job: self.job(place),
                stop: Arc::clone(&self.stops[place]),
            });
        }
        self.left.push(members.len());
        let batcher = Arc::clone(&self.options.batchers[plugin]);
        let (cache, sender) = (self.options.cache.clone(), sender.clone());
        thread::spawn(move || batch::work(batcher.as_ref(), members, cache.as_deref(), &sender));
    }

    fn job(&self, place: usize) -> Job {
        let task = &self.plan.tasks[place];
        Job {
            task: self.names[place].clone(),
            project: task.id.package.clone(),
            folder: task.folder.as_str().to_owned(),
            command: task
                .config
                .command
                .as_ref()
                .map_or_default(|line| line.value.clone()),
            arguments: self.extra(place),
            env: task
                .config
                .set_env
                .iter()
                .map(|(key, value)| (key.clone(), value.value.clone()))
                .collect(),
        }
    }

    fn begin(&mut self, place: usize) {
        let at = self.started.elapsed();
        self.began[place] = Some(at);
        self.observer.event(&Event::TaskStarted {
            place,
            at,
            task: self.names[place].clone(),
            hash: self.hash(place),
        });
    }

    fn launch(&mut self, place: usize, sender: &SyncSender<Message>) {
        self.begin(place);
        let task = &self.plan.tasks[place];
        let ends = task.kind == TaskKind::Script;
        let retries = if ends && !task.config.interactive() {
            task.config.retries()
        } else {
            0
        };
        let commands = (0..=retries).map(|_| self.command(place)).collect();
        let way = Way {
            watch: task.config.ready.as_ref().map(|ready| Watch {
                check: ready.check.value.clone(),
                timeout: Duration::from_secs(ready.timeout.value),
            }),
            limit: task.config.timeout().filter(|_| ends),
            interactive: task.config.interactive(),
            #[cfg(target_os = "linux")]
            trace: self.options.reads.is_some()
                || self
                    .options
                    .check_inputs
                    .as_ref()
                    .is_some_and(|check| !check.sandbox),
            terminal: self.consoles.get(place).cloned(),
            strict: self.options.strict_environment.is_some(),
            #[cfg(windows)]
            shell: self.shell(place),
            #[cfg(windows)]
            persistent: !ends,
        };
        let again = self.tried(place).then(|| Again {
            command: self.command(place),
            way: Way {
                strict: self.options.strict_environment.is_some(),
                #[cfg(windows)]
                shell: self.shell(place),
                ..Way::default()
            },
            folder: task.folder.as_str().to_owned(),
        });
        let (stop, sender) = (Arc::clone(&self.stops[place]), sender.clone());
        let cache = self.options.cache.clone();
        let check = self.options.check_inputs.clone();
        let launched = Launched {
            commands,
            way,
            again,
            reads: self.options.reads.clone(),
        };
        thread::spawn(move || {
            work(
                place,
                launched,
                cache.as_deref(),
                check.as_ref(),
                &stop,
                &sender,
            );
        });
    }

    #[cfg(windows)]
    fn shell(&self, place: usize) -> Option<String> {
        self.plan.tasks[place]
            .config
            .command
            .as_ref()
            .map(|line| launcher::command_line(&line.value, &self.extra(place)))
    }

    fn extra(&self, place: usize) -> Vec<String> {
        let task = &self.plan.tasks[place];
        let mut extra = task.config.arguments().to_vec();
        if task.requested {
            extra.extend_from_slice(&self.options.arguments);
        }
        extra
    }

    fn command(&self, place: usize) -> Command {
        let task = &self.plan.tasks[place];
        let extra = self.extra(place);
        let launcher = &self.options.launcher;
        let mut tasks = self.options.inherited_tasks.clone();
        tasks.push(self.names[place].clone());
        let mut command = if let Some(line) = &task.config.command {
            launcher::shell(&line.value, &extra)
        } else {
            let mut command = Command::new(&launcher.program);
            command.args(launcher.arguments(&task.id.script, &extra));
            command
        };
        if let Some(environment) = &self.options.strict_environment {
            command.env_clear().envs(environment[place].iter().cloned());
        }
        command
            .current_dir(self.options.root.join(task.folder.as_str()))
            .envs(
                self.options
                    .environment
                    .iter()
                    .map(|(key, value)| (key, value)),
            )
            .envs(
                task.config
                    .set_env
                    .iter()
                    .map(|(key, value)| (key, &value.value)),
            )
            .env(ROOT_VARIABLE, &self.options.root)
            .env(
                TASKS_VARIABLE,
                serde_json::to_string(&tasks).expect("task names always serialize to JSON"),
            );
        command
    }

    fn hash(&self, place: usize) -> Option<String> {
        self.options
            .cache
            .as_ref()
            .and_then(|cache| cache.hash(place))
    }

    fn finish(&mut self, place: usize, exit_code: i32, cached: bool) {
        if std::mem::replace(&mut self.running[place], false) {
            self.active -= 1;
        }
        if self.alone == Some(place) {
            self.alone = None;
        }
        if std::mem::take(&mut self.holding[place]) {
            self.busy.remove(self.plan.tasks[place].folder.as_str());
        }
        let last = self.group[place].is_none_or(|group| {
            self.left[group] -= 1;
            self.left[group] == 0
        });
        if self.plan.tasks[place].kind == TaskKind::Script && last {
            self.slots += 1;
            self.scripts -= 1;
        }
        let at = self.started.elapsed();
        let ended = self.ended[place];
        let status = match exit_code {
            0 if cached => Status::Cached,
            0 if self.stopping.is_none() => Status::Passed,
            _ if ended || self.stopping.is_some() => Status::Stopped,
            _ => Status::Failed,
        };
        self.observer.event(&Event::TaskFinished {
            place,
            at,
            task: self.names[place].clone(),
            status,
            exit_code: (status != Status::Stopped).then_some(exit_code),
            duration: at.saturating_sub(self.began[place].unwrap_or(at)),
        });
        match status {
            Status::Passed => self.passed += 1,
            Status::Cached => {
                self.passed += 1;
                self.cached += 1;
            }
            Status::Failed => self.fail(place, exit_code),
            Status::Stopped if ended => self.passed += 1,
            Status::Stopped => {}
        }
        for &other in &self.plan.tasks[place].with {
            self.end(other);
        }
        self.release(place);
    }

    fn end(&mut self, place: usize) {
        if self.running[place] {
            self.ended[place] = true;
            self.stops[place].fetch_max(TERMINATED, Ordering::Relaxed);
        }
    }

    fn wind_down(&mut self) {
        let waiting = (0..self.plan.tasks.len())
            .any(|place| self.began[place].is_none() && !self.skipped[place]);
        let kept = self.plan.tasks.iter().enumerate().any(|(place, task)| {
            self.running[place] && (task.kind == TaskKind::Script || task.requested)
        });
        if self.stopping.is_none() && !waiting && !kept {
            for place in 0..self.plan.tasks.len() {
                self.end(place);
            }
        }
    }

    fn fail(&mut self, place: usize, exit_code: i32) {
        self.failures.push(Failure {
            task: self.plan.tasks[place].id.clone(),
            exit_code,
        });
        match self.options.continue_mode {
            Continue::Never => {
                self.stopping = Some(Instant::now());
                self.signal(TERMINATED);
            }
            Continue::DependenciesSuccessful => {
                let mut stack = self.dependents[place].clone();
                while let Some(dependent) = stack.pop() {
                    if !self.skipped[dependent] {
                        self.skipped[dependent] = true;
                        self.ready.remove(&dependent);
                        stack.extend(&self.dependents[dependent]);
                    }
                }
            }
            Continue::Always => {}
        }
    }

    fn release(&mut self, place: usize) {
        if std::mem::replace(&mut self.released[place], true) {
            return;
        }
        for dependent in &self.dependents[place] {
            self.waiting[*dependent] -= 1;
            if self.waiting[*dependent] == 0 && !self.skipped[*dependent] {
                self.ready.insert(*dependent);
            }
        }
    }

    fn signal(&self, level: u8) {
        for stop in &self.stops {
            stop.fetch_max(level, Ordering::Relaxed);
        }
    }

    fn stop(&mut self) {
        match self.interrupted {
            None => {
                self.interrupted = Some(Instant::now());
                self.stopping.get_or_insert_with(Instant::now);
                self.signal(INTERRUPTED);
            }
            Some(first) if first.elapsed() > SECOND_INTERRUPT => self.signal(KILLED),
            Some(_) => {}
        }
    }

    fn restart(&mut self, place: usize) {
        if self.running.get(place) == Some(&true)
            && self.plan.tasks[place].kind == TaskKind::LongRunning
            && self.stopping.is_none()
            && !self.ended[place]
        {
            self.restarting[place] = true;
            self.stops[place].fetch_max(TERMINATED, Ordering::Relaxed);
        }
    }

    fn check_stop(&mut self) {
        while let Ok(control) = self.controls.try_recv() {
            match control {
                Control::Stop => {
                    self.patient = true;
                    self.stop();
                }
                Control::Cancel => self.stop(),
                Control::Restart(place) => self.restart(place),
                Control::Input(place, bytes) => {
                    if let Some(console) = self.consoles.get(place) {
                        console.write(&bytes);
                    }
                }
                Control::Resize(size) => {
                    for console in &self.consoles {
                        console.resize(size);
                    }
                }
            }
        }
        if !self.patient
            && self
                .stopping
                .is_some_and(|since| since.elapsed() > PATIENCE)
        {
            self.signal(KILLED);
        }
    }
}

struct Launched {
    commands: Vec<Command>,
    way: Way,
    again: Option<Again>,
    reads: Option<Arc<dyn Reads>>,
}

fn attempts(
    place: usize,
    commands: Vec<Command>,
    way: &Way,
    stop: &AtomicU8,
    messages: &SyncSender<Message>,
    log: &Log,
) -> process::Ended {
    let tries = commands.len();
    let mut failed = Vec::new();
    let mut commands = commands.into_iter();
    let mut ended = process::Ended {
        exit_code: 1,
        read: None,
        timed_out: false,
    };
    while let Some(command) = commands.next() {
        if let Some(log) = log
            && let Ok(mut log) = log.lock()
        {
            log.clear();
        }
        ended = process::execute(place, command, way, stop, messages, log);
        if ended.timed_out {
            let _ = messages.send(Message::Notice {
                place,
                notice: timed_out(way),
            });
        }
        if ended.exit_code == 0 || stop.load(Ordering::Relaxed) != RUNNING {
            break;
        }
        failed.push(ended.exit_code);
        if commands.len() > 0 {
            process::say(
                place,
                messages,
                &format!(
                    "Axle is running this task again, try {} of {tries}",
                    failed.len() + 1
                ),
            );
        }
    }
    if ended.exit_code == 0 && !failed.is_empty() {
        let _ = messages.send(Message::Notice {
            place,
            notice: Notice::new(
                "task-passed-on-retry",
                &format!(
                    "this task failed, then passed on try {} of {tries}, so it may be flaky",
                    failed.len() + 1
                ),
                "Look for what changes between runs, such as timing, test order, shared state or the network, so it passes the first time.",
            ),
        });
    }
    ended
}

fn timed_out(way: &Way) -> Notice {
    Notice::new(
        "task-timed-out",
        &format!(
            "ran longer than its timeout of {}, so Axle stopped it",
            way.limit
                .map_or_else(String::new, |limit| Timeout(limit).to_string())
        ),
        "Find out why it hangs or got slower, or give it more time with a longer timeout in axle.toml.",
    )
}

fn work(
    place: usize,
    launched: Launched,
    cache: Option<&dyn Cache>,
    check: Option<&CheckInputs>,
    stop: &AtomicU8,
    messages: &SyncSender<Message>,
) {
    let log = match process::lookup(place, cache, messages) {
        Lookup::Replayed => return,
        Lookup::Missed => Some(Arc::new(Mutex::new(Vec::new()))),
        Lookup::Off => None,
    };
    let Launched {
        commands,
        way,
        again,
        reads,
    } = launched;
    let trial = again
        .zip(check)
        .and_then(|(again, check)| Some((again, check.inputs.trial(place)?)));
    let started = Instant::now();
    let since = SystemTime::now();
    let ended = attempts(place, commands, &way, stop, messages, &log);
    let mut exit_code = ended.exit_code;
    let mut found = Vec::new();
    if let (Some(check), Some(read)) = (check, &ended.read) {
        found.extend(
            check
                .inputs
                .undeclared(place, read, since)
                .into_iter()
                .map(|file| (InputProblem::Read, Some(file))),
        );
    }
    if let Some((again, mut trial)) = trial
        && exit_code == 0
        && stop.load(Ordering::Relaxed) == RUNNING
    {
        found = check::again(place, again, trial.as_mut(), stop, messages);
    }
    if report_inputs(place, check, exit_code, found, messages) {
        exit_code = 1;
    }
    if let (Some(reads), Some(read), 0) = (reads, &ended.read, exit_code) {
        reads.seen(place, read, since);
    }
    if exit_code == 0
        && stop.load(Ordering::Relaxed) == RUNNING
        && let (Some(cache), Some(log)) = (cache, log)
    {
        let log = log
            .lock()
            .map_or_else(|_| Vec::new(), |mut log| std::mem::take(&mut *log));
        process::saved(place, messages, cache.store(place, &log, started.elapsed()));
    }
    let _ = messages.send(Message::Finished {
        place,
        exit_code,
        cached: false,
    });
}

fn report_inputs(
    place: usize,
    check: Option<&CheckInputs>,
    exit_code: i32,
    found: Vec<(InputProblem, Option<String>)>,
    messages: &SyncSender<Message>,
) -> bool {
    let fails = check.is_some_and(|check| check.fail) && exit_code == 0 && !found.is_empty();
    if fails {
        process::say(
            place,
            messages,
            if check.is_some_and(|check| check.sandbox) {
                "Axle failed this task: it didn't do the same with only its inputs"
            } else {
                "Axle failed this task: it read files that aren't among its inputs"
            },
        );
    }
    for (reason, file) in found {
        let _ = messages.send(Message::Undeclared {
            place,
            reason,
            file,
        });
    }
    fails
}
