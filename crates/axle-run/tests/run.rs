use std::collections::BTreeMap;
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use axle_config::{Check, Continue, Ready, Source, Sourced};
use axle_paths::RelativePath;
use axle_run::{
    Batcher, Cache, Checked, Control, Event, Job, Launcher, Line, Observer, Options, Saved,
    Skipped, Status, Stream, Summary, inherited_tasks, run, started_by_itself,
};
use axle_task_graph::{Plan, Task, TaskId, TaskKind};
use axle_test_utils::{TempDir, repo};

struct Ran {
    dir: TempDir,
    summary: Summary,
    events: Vec<Event>,
}

impl Ran {
    fn log(&self) -> Vec<String> {
        fs::read_to_string(self.dir.path().join("log.txt"))
            .unwrap_or_default()
            .lines()
            .map(ToOwned::to_owned)
            .collect()
    }

    fn lines(&self) -> Vec<(Stream, String)> {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::Output { stream, line, .. } => {
                    Some((*stream, String::from_utf8_lossy(line).into_owned()))
                }
                _ => None,
            })
            .collect()
    }

    fn skipped(&self) -> Vec<(String, Skipped)> {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::TaskSkipped { task, reason, .. } => Some((task.clone(), *reason)),
                _ => None,
            })
            .collect()
    }

    fn statuses(&self) -> Vec<(String, Status)> {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::TaskFinished { task, status, .. } => Some((task.clone(), *status)),
                _ => None,
            })
            .collect()
    }
}

fn task(package: &str, script: &str, waits_for: &[usize]) -> Task {
    Task {
        id: TaskId {
            package: package.to_owned(),
            script: script.to_owned(),
        },
        folder: RelativePath::new(Path::new("")),
        waits_for: waits_for.to_vec(),
        with: Vec::new(),
        kind: TaskKind::Script,
        requested: true,
        variant: None,
        inputs: None,
        selection: None,
        config: axle_config::Task::default(),
    }
}

const fn plan(tasks: Vec<Task>) -> Plan {
    Plan {
        tasks,
        global: None,
        warnings: Vec::new(),
    }
}

fn launcher() -> Launcher {
    Launcher {
        program: "node".into(),
        before_script: vec![format!("{}/tests/script.mjs", env!("CARGO_MANIFEST_DIR"))],
        separator: false,
    }
}

fn options(dir: &TempDir, concurrency: usize) -> Options {
    Options {
        root: dir.path().to_path_buf(),
        launcher: launcher(),
        concurrency: NonZeroUsize::new(concurrency).expect("at least one"),
        continue_mode: Continue::Never,
        arguments: Vec::new(),
        environment: Vec::new(),
        strict_environment: None,
        cache: None,
        check_inputs: None,
        reads: None,
        terminal: None,
        inherited_tasks: Vec::new(),
        batchers: BTreeMap::new(),
    }
}

fn start(plan: &Plan, concurrency: usize, change: impl FnOnce(&mut Options)) -> Ran {
    let dir = repo(&[("packages/a/package.json", "{}")]);
    let mut options = options(&dir, concurrency);
    let (_stop, controls) = mpsc::channel();
    change(&mut options);
    let mut events = Vec::new();
    let summary = run(plan, &options, &controls, &mut |event: &Event| {
        events.push(event.clone());
    });
    Ran {
        dir,
        summary,
        events,
    }
}

#[test]
fn never_starts_a_task_before_the_ones_it_waits_for() {
    let ran = start(
        &plan(vec![
            task("core", "wait:100", &[]),
            task("ui", "wait:50", &[0]),
            task("web", "wait:1", &[0, 1]),
        ]),
        8,
        |_| {},
    );
    assert_eq!(
        ran.log(),
        [
            "start core#wait:100",
            "end core#wait:100",
            "start ui#wait:50",
            "end ui#wait:50",
            "start web#wait:1",
            "end web#wait:1",
        ]
    );
    assert_eq!((ran.summary.passed, ran.summary.exit_code()), (3, 0));
}

#[test]
fn runs_independent_tasks_at_once_up_to_the_limit() {
    let tasks = |wait: &str| {
        plan(
            ["a", "b", "c", "d"]
                .map(|name| task(name, wait, &[]))
                .into(),
        )
    };
    let at_once = |ran: &Ran| {
        let (mut now, mut most) = (0_usize, 0);
        for line in ran.log() {
            if line.starts_with("start") {
                now += 1;
            } else {
                now -= 1;
            }
            most = most.max(now);
        }
        most
    };
    assert!(at_once(&start(&tasks("wait:3000"), 4, |_| {})) > 1);
    assert_eq!(at_once(&start(&tasks("wait:20"), 1, |_| {})), 1);
}

#[test]
fn starts_long_running_tasks_beyond_the_limit() {
    let mut tasks = ["a", "b", "c"].map(|name| task(name, "wait:3000", &[]));
    for task in &mut tasks {
        task.kind = TaskKind::LongRunning;
    }
    let ran = start(&plan(tasks.into()), 1, |_| {});
    let log = ran.log();
    assert!(
        log[..3].iter().all(|line| line.starts_with("start")),
        "{log:?}"
    );
}

#[test]
fn stops_running_tasks_after_the_first_failure() {
    let started = Instant::now();
    let ran = start(
        &plan(vec![
            task("bad", "fail:3", &[]),
            task("slow", "wait:30000", &[]),
            task("after", "wait:1", &[0]),
        ]),
        4,
        |_| {},
    );
    assert!(started.elapsed() < Duration::from_secs(15));
    assert_eq!(ran.summary.exit_code(), 3);
    assert_eq!(
        (ran.summary.passed, ran.summary.failed, ran.summary.skipped),
        (0, 1, 2)
    );
    assert_eq!(
        ran.skipped(),
        [("after#wait:1".to_owned(), Skipped::Stopped)]
    );
    assert!(
        ran.statuses()
            .contains(&("slow#wait:30000".to_owned(), Status::Stopped))
    );
}

#[test]
fn keeps_going_after_a_failure_when_asked() {
    let tasks = || {
        plan(vec![
            task("bad", "fail:3", &[]),
            task("after", "wait:1", &[0]),
            task("other", "wait:1", &[]),
        ])
    };
    let always = start(&tasks(), 4, |options| {
        options.continue_mode = Continue::Always;
    });
    assert_eq!((always.summary.passed, always.summary.skipped), (2, 0));
    let successful = start(&tasks(), 4, |options| {
        options.continue_mode = Continue::DependenciesSuccessful;
    });
    assert_eq!(
        (successful.summary.passed, successful.summary.skipped),
        (1, 1)
    );
    assert_eq!(
        successful.skipped(),
        [("after#wait:1".to_owned(), Skipped::DependencyFailed)]
    );
    assert_eq!(successful.summary.exit_code(), 3);
}

#[test]
fn passes_output_on_line_by_line_with_its_stream() {
    let ran = start(
        &plan(vec![
            task("a", "print:hello", &[]),
            task("b", "warn:careful", &[0]),
        ]),
        1,
        |_| {},
    );
    assert_eq!(
        ran.lines(),
        [
            (Stream::Stdout, "hello".to_owned()),
            (Stream::Stderr, "careful".to_owned())
        ]
    );
}

#[test]
fn passes_arguments_only_to_the_tasks_that_were_named() {
    let mut dependency = task("a", "args", &[]);
    dependency.requested = false;
    let ran = start(
        &plan(vec![dependency, task("b", "args", &[0])]),
        1,
        |options| {
            options.arguments = vec!["--watch".to_owned(), "a b".to_owned()];
        },
    );
    let lines: Vec<String> = ran.lines().into_iter().map(|(_, line)| line).collect();
    assert_eq!(lines, ["[]", r#"["--watch","a b"]"#]);
}

#[test]
fn runs_each_script_in_its_packages_folder() {
    let mut inside = task("a", "where", &[]);
    inside.folder = RelativePath::new(Path::new("packages/a"));
    let ran = start(&plan(vec![inside]), 1, |_| {});
    let folder = ran.lines()[0].1.replace('\\', "/");
    assert!(folder.ends_with("packages/a"), "{folder}");
}

#[test]
fn reports_a_program_that_cannot_start() {
    let ran = start(&plan(vec![task("a", "x", &[])]), 1, |options| {
        options.launcher.program = "axle-no-such-program".into();
    });
    assert_eq!(ran.summary.exit_code(), 1);
    assert!(ran.lines()[0].1.contains("couldn't run"));
}

#[test]
fn does_not_wait_for_a_process_a_finished_task_left_behind() {
    let started = Instant::now();
    let ran = start(&plan(vec![task("a", "daemon:8000", &[])]), 1, |_| {});
    assert_eq!(ran.summary.passed, 1);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn stops_everything_a_task_started_when_interrupted() {
    let dir = repo(&[]);
    let plan = plan(vec![task("a", "child:9000", &[])]);
    let options = options(&dir, 1);
    let (stop, controls) = mpsc::channel();
    let started = Instant::now();
    let summary = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(1500));
            stop.send(Control::Cancel).expect("the run listens");
        });
        run(&plan, &options, &controls, &mut |_: &Event| {})
    });
    assert_eq!(summary.exit_code(), 130);
    assert!(started.elapsed() < Duration::from_secs(9));
    thread::sleep(
        Duration::from_secs(10).saturating_sub(started.elapsed()) + Duration::from_secs(1),
    );
    let log = fs::read_to_string(dir.path().join("log.txt")).expect("the log is readable");
    assert!(!log.contains("late"), "{log}");
}

#[test]
fn recognises_a_task_that_starts_itself() {
    let plan = plan(vec![task("//", "build", &[])]);
    let root = Path::new("/repo");
    let inherited = inherited_tasks(root, Some("/repo"), Some(r#"["web#dev","//#build"]"#));
    assert_eq!(
        started_by_itself(&plan, &inherited).map(|id| id.to_string()),
        Some("//#build".to_owned())
    );
    let elsewhere = inherited_tasks(root, Some("/other"), Some(r#"["//#build"]"#));
    assert_eq!(started_by_itself(&plan, &elsewhere), None);
}

#[test]
fn writes_events_as_json() {
    let event = Event::TaskFinished {
        place: 0,
        at: Duration::ZERO,
        task: "a#build".to_owned(),
        status: Status::Failed,
        exit_code: Some(2),
        duration: Duration::from_millis(12),
    };
    assert_eq!(
        serde_json::to_value(&event).expect("the event is JSON"),
        serde_json::json!({
            "event": "task-finished",
            "task": "a#build",
            "status": "failed",
            "exitCode": 2,
            "durationMs": 12
        })
    );
}

#[test]
fn recognises_a_script_with_a_comma_in_its_name() {
    let script = "print:one,two";
    let plan = plan(vec![task("a", script, &[])]);
    let root = Path::new("/repo");
    let inherited = inherited_tasks(root, Some("/repo"), Some(r#"["a#print:one,two"]"#));
    assert!(started_by_itself(&plan, &inherited).is_some());
    assert_eq!(start(&plan, 1, |_| {}).log()[0], "start a#print:one,two");
}

fn wait_for(dir: &TempDir, text: &str) {
    let log = dir.path().join("log.txt");
    let started = Instant::now();
    while !fs::read_to_string(&log).is_ok_and(|log| log.contains(text)) {
        assert!(started.elapsed() < Duration::from_secs(30), "no {text}");
        thread::sleep(Duration::from_millis(20));
    }
}

struct InterruptsWhenTaskEnds<'a> {
    dir: &'a TempDir,
    stop: &'a Sender<Control>,
    sent: bool,
    statuses: Vec<Status>,
}

impl Observer for InterruptsWhenTaskEnds<'_> {
    fn event(&mut self, event: &Event) {
        if let Event::TaskFinished { status, .. } = event {
            self.statuses.push(*status);
        }
    }

    fn idle(&mut self) {
        if !std::mem::replace(&mut self.sent, true) {
            self.stop.send(Control::Stop).expect("the run listens");
            wait_for(self.dir, "end");
            thread::sleep(Duration::from_secs(1));
        }
    }
}

#[test]
fn does_not_count_a_task_that_ends_with_the_interrupt_as_failed() {
    let dir = repo(&[]);
    let plan = plan(vec![task("a", "fail:3", &[]), task("b", "wait:1", &[0])]);
    let mut options = options(&dir, 1);
    let (stop, controls) = mpsc::channel();
    options.continue_mode = Continue::Always;
    let mut observer = InterruptsWhenTaskEnds {
        dir: &dir,
        stop: &stop,
        sent: false,
        statuses: Vec::new(),
    };
    let summary = run(&plan, &options, &controls, &mut observer);
    assert_eq!(observer.statuses, [Status::Stopped]);
    assert_eq!((summary.failed, summary.exit_code()), (0, 130));
}

#[test]
fn ends_tasks_by_force_after_a_second_interrupt() {
    let dir = repo(&[]);
    let plan = plan(vec![task("a", "stubborn", &[])]);
    let options = options(&dir, 1);
    let (stop, controls) = mpsc::channel();
    let first = thread::scope(|scope| {
        let interrupts = scope.spawn(|| {
            wait_for(&dir, "start");
            let first = Instant::now();
            stop.send(Control::Stop).expect("the run listens");
            thread::sleep(Duration::from_secs(1));
            stop.send(Control::Stop).expect("the run listens");
            first
        });
        let summary = run(&plan, &options, &controls, &mut |_: &Event| {});
        assert_eq!(summary.exit_code(), 130);
        interrupts.join().expect("the interrupts are sent")
    });
    assert!(first.elapsed() < Duration::from_secs(4));
}

#[test]
fn ends_a_task_at_once_when_a_batch_file_asks_whether_to_stop() {
    let dir = repo(&[]);
    let plan = plan(vec![task("a", "asks", &[])]);
    let options = options(&dir, 1);
    let (stop, controls) = mpsc::channel();
    let mut printed = Vec::new();
    let first = thread::scope(|scope| {
        let interrupts = scope.spawn(|| {
            wait_for(&dir, "start");
            thread::sleep(Duration::from_millis(300));
            let first = Instant::now();
            stop.send(Control::Stop).expect("the run listens");
            first
        });
        let summary = run(&plan, &options, &controls, &mut |event: &Event| {
            if let Event::Output { line, .. } = event {
                printed.push(String::from_utf8_lossy(line).into_owned());
            }
        });
        assert_eq!(summary.exit_code(), 130);
        interrupts.join().expect("the interrupt is sent")
    });
    assert!(first.elapsed() < Duration::from_secs(4));
    assert!(
        !printed
            .iter()
            .any(|line| line.contains("Terminate batch job")),
        "{printed:?}"
    );
}

#[test]
fn takes_interrupts_that_arrive_together_as_one() {
    let dir = repo(&[]);
    let plan = plan(vec![task("a", "stubborn", &[])]);
    let options = options(&dir, 1);
    let (stop, controls) = mpsc::channel();
    let first = thread::scope(|scope| {
        let interrupts = scope.spawn(|| {
            wait_for(&dir, "start");
            let first = Instant::now();
            stop.send(Control::Stop).expect("the run listens");
            thread::sleep(Duration::from_millis(150));
            stop.send(Control::Stop).expect("the run listens");
            thread::sleep(Duration::from_secs(3));
            stop.send(Control::Stop).expect("the run listens");
            first
        });
        run(&plan, &options, &controls, &mut |_: &Event| {});
        interrupts.join().expect("the interrupts are sent")
    });
    assert!(
        first.elapsed() > Duration::from_secs(3),
        "the second interrupt ended the task"
    );
    assert!(first.elapsed() < Duration::from_secs(10));
}

#[test]
fn waits_for_tasks_to_shut_down_after_an_interrupt() {
    let dir = repo(&[]);
    let plan = plan(vec![task("a", "slow-stop:6000", &[])]);
    let options = options(&dir, 1);
    let (stop, controls) = mpsc::channel();
    let summary = thread::scope(|scope| {
        scope.spawn(|| {
            wait_for(&dir, "start");
            stop.send(Control::Stop).expect("the run listens");
        });
        run(&plan, &options, &controls, &mut |_: &Event| {})
    });
    assert_eq!(summary.exit_code(), 130);
    let log = fs::read_to_string(dir.path().join("log.txt")).expect("the log is readable");
    assert!(log.contains("cleaned"), "{log}");
}

#[test]
fn ends_tasks_by_force_when_axle_cancels_a_run() {
    let dir = repo(&[]);
    let plan = plan(vec![task("a", "stubborn", &[])]);
    let options = options(&dir, 1);
    let (stop, controls) = mpsc::channel();
    let first = thread::scope(|scope| {
        let cancel = scope.spawn(|| {
            wait_for(&dir, "start");
            stop.send(Control::Cancel).expect("the run listens");
            Instant::now()
        });
        run(&plan, &options, &controls, &mut |_: &Event| {});
        cancel.join().expect("the run is cancelled")
    });
    assert!(first.elapsed() > Duration::from_secs(4));
    assert!(first.elapsed() < Duration::from_secs(15));
}

fn set<T>(value: T) -> Sourced<T> {
    Sourced::new(value, Source::Default)
}

fn persistent(package: &str, script: &str, ready: Option<(Check, u64)>) -> Task {
    let mut task = task(package, script, &[]);
    task.kind = TaskKind::LongRunning;
    task.requested = false;
    task.config.ready = ready.map(|(check, timeout)| Ready {
        check: Sourced::new(check, Source::Default),
        timeout: Sourced::new(timeout, Source::Default),
    });
    task
}

#[test]
fn runs_a_configured_command_through_the_shell_with_its_arguments_and_variables() {
    let script = format!("{}/tests/script.mjs", env!("CARGO_MANIFEST_DIR")).replace('\\', "/");
    let mut shell = task("a", "build", &[]);
    shell.config.command = Some(set(format!("node \"{script}\" args")));
    shell.config.arguments = Some(set(vec!["--mode".to_owned(), "a b".to_owned()]));
    let mut variable = task("b", "env:STAGE", &[0]);
    variable.config.set_env.insert(
        "STAGE".to_owned(),
        Sourced::new("test".to_owned(), Source::Default),
    );
    let ran = start(&plan(vec![shell, variable]), 1, |options| {
        options.arguments = vec!["--watch".to_owned()];
    });
    let lines: Vec<String> = ran.lines().into_iter().map(|(_, line)| line).collect();
    assert_eq!(lines, [r#"["--mode","a b","--watch"]"#, "test"]);
}

#[test]
fn starts_a_waiting_task_once_a_persistent_task_is_ready_and_then_stops_it() {
    let started = Instant::now();
    let server = persistent(
        "api",
        "serve:listening",
        Some((Check::Log("listening".to_owned()), 30)),
    );
    let ran = start(&plan(vec![server, task("web", "wait:1", &[0])]), 2, |_| {});
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!((ran.summary.passed, ran.summary.failed), (2, 0));
    assert!(ran.events.iter().any(
        |event| matches!(event, Event::TaskReady { task, .. } if task == "api#serve:listening")
    ));
    assert_eq!(
        ran.statuses(),
        [
            ("web#wait:1".to_owned(), Status::Passed),
            ("api#serve:listening".to_owned(), Status::Stopped)
        ]
    );
}

#[test]
fn finds_the_ready_text_in_a_line_with_colours() {
    let server = persistent(
        "app",
        "paint:Local",
        Some((Check::Log("Local:".to_owned()), 30)),
    );
    let ran = start(&plan(vec![server, task("web", "wait:1", &[0])]), 2, |_| {});
    assert_eq!((ran.summary.passed, ran.summary.failed), (2, 0));
    assert!(
        ran.events.iter().any(
            |event| matches!(event, Event::TaskReady { task, .. } if task == "app#paint:Local")
        )
    );
}

#[test]
fn fails_a_persistent_task_that_is_not_ready_in_time() {
    let server = persistent("api", "serve:starting", Some((Check::Port(1), 1)));
    let ran = start(&plan(vec![server, task("web", "wait:1", &[0])]), 2, |_| {});
    assert_eq!((ran.summary.failed, ran.summary.exit_code()), (1, 1));
    let lines: Vec<String> = ran.lines().into_iter().map(|(_, line)| line).collect();
    assert!(
        lines.contains(
            &"Axle stopped this task: it wasn't ready after 1 seconds, waiting for port 1"
                .to_owned()
        ),
        "{lines:?}"
    );
    assert!(!ran.log().iter().any(|line| line.starts_with("start web")));
}

#[test]
fn stops_the_tasks_started_with_a_persistent_task_when_it_ends() {
    let mut owner = task("web", "wait:300", &[]);
    owner.kind = TaskKind::LongRunning;
    owner.with = vec![1];
    let helper = persistent("api", "serve:up", None);
    let started = Instant::now();
    let ran = start(&plan(vec![owner, helper]), 2, |_| {});
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!((ran.summary.passed, ran.summary.failed), (2, 0));
}

#[test]
fn runs_an_exclusive_task_alone() {
    let mut alone = task("b", "wait:1", &[]);
    alone.config.exclusive = Some(set(true));
    let ran = start(
        &plan(vec![
            task("a", "wait:300", &[]),
            alone,
            task("c", "wait:300", &[]),
        ]),
        4,
        |_| {},
    );
    let log = ran.log();
    let at = |line: &str| log.iter().position(|seen| seen == line).expect(line);
    assert!(at("start b#wait:1") > at("end a#wait:300"), "{log:?}");
    assert!(at("start c#wait:300") > at("end b#wait:1"), "{log:?}");
}

fn warnings(ran: &Ran) -> Vec<&'static str> {
    ran.events
        .iter()
        .filter_map(|event| match event {
            Event::Warning { code, .. } => Some(*code),
            _ => None,
        })
        .collect()
}

#[test]
fn runs_a_failing_task_again_and_warns_when_it_passes_on_a_later_try() {
    let mut flaky = task("a", "flaky:2", &[]);
    flaky.config.retries = Some(set(2));
    let ran = start(&plan(vec![flaky]), 1, |_| {});
    assert_eq!((ran.summary.passed, ran.summary.failed), (1, 0));
    assert_eq!(warnings(&ran), ["task-passed-on-retry"]);
    let lines: Vec<String> = ran.lines().into_iter().map(|(_, line)| line).collect();
    assert!(
        lines.contains(&"Axle is running this task again, try 3 of 3".to_owned()),
        "{lines:?}"
    );
}

#[test]
fn fails_a_task_that_still_fails_after_its_retries() {
    let mut flaky = task("a", "flaky:5", &[]);
    flaky.config.retries = Some(set(1));
    let ran = start(&plan(vec![flaky]), 1, |_| {});
    assert_eq!((ran.summary.passed, ran.summary.failed), (0, 1));
    assert_eq!(warnings(&ran), [] as [&str; 0]);
    let tries = fs::read_to_string(ran.dir.path().join("tries.txt")).expect("the task ran");
    assert_eq!(tries, "2");
}

#[test]
fn stops_and_fails_a_task_that_runs_longer_than_its_timeout() {
    let mut slow = task("a", "wait:60000", &[]);
    slow.config.timeout = Some(set(axle_config::Timeout(Duration::from_secs(1))));
    let started = Instant::now();
    let ran = start(&plan(vec![slow]), 1, |_| {});
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!(
        ran.statuses(),
        [("a#wait:60000".to_owned(), Status::Failed)]
    );
    assert_eq!(warnings(&ran), ["task-timed-out"]);
    assert!(
        ran.lines()
            .iter()
            .any(|(_, line)| line == "Axle stopped this task: it ran longer than its timeout of 1s"),
        "{:?}",
        ran.lines()
    );
}

#[derive(Debug, Default)]
struct Fake {
    batches: Mutex<Vec<Vec<String>>>,
    broken: bool,
    stray: bool,
}

impl Batcher for Fake {
    fn run(
        &self,
        jobs: &[Job],
        output: &mut dyn FnMut(usize, Stream, Vec<u8>),
        _stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<i32>, String> {
        let names = jobs.iter().map(|job| job.task.clone()).collect();
        self.batches.lock().expect("unpoisoned").push(names);
        if self.broken {
            return Err("the plugin fake crashed".to_owned());
        }
        if self.stray {
            output(jobs.len(), Stream::Stdout, b"stray".to_vec());
        }
        Ok(jobs
            .iter()
            .enumerate()
            .map(|(position, job)| {
                output(
                    position,
                    Stream::Stdout,
                    format!("{} in {}", job.command, job.project).into_bytes(),
                );
                i32::from(job.command == "fail")
            })
            .collect())
    }
}

fn batched(package: &str, command: &str, waits_for: &[usize]) -> Task {
    let mut task = task(package, "test", waits_for);
    task.config.command = Some(Sourced::new(
        command.to_owned(),
        Source::Plugin("fake".to_owned()),
    ));
    task.config.batch = Some(set(true));
    task
}

fn start_batched(tasks: Vec<Task>, fake: Fake) -> (Ran, Vec<Vec<String>>) {
    let fake = Arc::new(fake);
    let shared = Arc::clone(&fake) as Arc<dyn Batcher>;
    let ran = start(&plan(tasks), 1, |options| {
        options.batchers.insert("fake".to_owned(), shared);
    });
    let batches = fake.batches.lock().expect("unpoisoned").clone();
    (ran, batches)
}

#[test]
fn runs_the_ready_tasks_of_a_plugin_together_in_one_slot() {
    let (ran, batches) = start_batched(
        vec![
            batched("a", "vitest", &[]),
            batched("b", "vitest", &[]),
            batched("c", "vitest", &[0]),
        ],
        Fake::default(),
    );
    assert_eq!(batches, [vec!["a#test", "b#test"], vec!["c#test"]]);
    let lines: Vec<String> = ran.lines().into_iter().map(|(_, line)| line).collect();
    assert_eq!(lines, ["vitest in a", "vitest in b", "vitest in c"]);
    assert_eq!((ran.summary.passed, ran.summary.failed), (3, 0));
}

#[test]
fn fails_each_task_of_a_batch_on_its_own() {
    let (ran, _) = start_batched(
        vec![batched("a", "vitest", &[]), batched("b", "fail", &[])],
        Fake::default(),
    );
    assert_eq!(
        ran.statuses(),
        [
            ("a#test".to_owned(), Status::Passed),
            ("b#test".to_owned(), Status::Failed)
        ]
    );
}

#[test]
fn fails_every_task_of_a_batch_the_plugin_could_not_run() {
    let (ran, _) = start_batched(
        vec![batched("a", "vitest", &[]), batched("b", "vitest", &[])],
        Fake {
            broken: true,
            ..Fake::default()
        },
    );
    assert_eq!(
        ran.statuses(),
        [
            ("a#test".to_owned(), Status::Failed),
            ("b#test".to_owned(), Status::Stopped)
        ]
    );
    assert_eq!(
        ran.lines(),
        [
            (Stream::Stderr, "the plugin fake crashed".to_owned()),
            (Stream::Stderr, "the plugin fake crashed".to_owned())
        ]
    );
}

#[test]
fn runs_a_batched_task_on_its_own_without_its_plugin() {
    let mut task = batched("a", "node --version", &[]);
    task.config.batch = Some(set(false));
    let (ran, batches) = start_batched(vec![task], Fake::default());
    assert_eq!(batches, Vec::<Vec<String>>::new());
    assert_eq!(ran.summary.passed, 1);
}

#[test]
fn ignores_output_a_plugin_reports_for_a_task_outside_the_batch() {
    let (ran, _) = start_batched(
        vec![batched("a", "vitest", &[])],
        Fake {
            stray: true,
            ..Fake::default()
        },
    );
    assert_eq!(ran.lines(), [(Stream::Stdout, "vitest in a".to_owned())]);
    assert_eq!(ran.summary.passed, 1);
}

#[test]
fn does_not_restart_a_persistent_task_the_run_has_ended() {
    let dir = repo(&[]);
    let plan = plan(vec![
        persistent("api", "serve:up", None),
        task("web", "wait:300", &[]),
    ]);
    let options = options(&dir, 2);
    let (control, controls) = mpsc::channel();
    let started = Instant::now();
    let mut restarted = false;
    let summary = run(
        &plan,
        &options,
        &controls,
        &mut |event: &Event| match event {
            Event::TaskFinished { place: 1, .. } => {
                control.send(Control::Restart(0)).expect("the run listens");
            }
            Event::TaskRestarted { .. } => restarted = true,
            _ => {}
        },
    );
    assert!(!restarted);
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!((summary.passed, summary.failed), (2, 0));
}

#[test]
fn skips_a_task_that_was_ready_when_the_persistent_task_it_waits_for_fails() {
    let script = format!("{}/tests/script.mjs", env!("CARGO_MANIFEST_DIR")).replace('\\', "/");
    let mut server = persistent(
        "api",
        "serve",
        Some((Check::Log("listening".to_owned()), 30)),
    );
    server.config.command = Some(set(format!(
        "node \"{script}\" print:listening && node \"{script}\" fail:3"
    )));
    let ran = start(
        &plan(vec![
            server,
            task("slow", "wait:4000", &[]),
            task("web", "wait:1", &[0]),
        ]),
        1,
        |options| options.continue_mode = Continue::DependenciesSuccessful,
    );
    assert_eq!(
        ran.skipped(),
        [("web#wait:1".to_owned(), Skipped::DependencyFailed)]
    );
    assert!(!ran.log().iter().any(|line| line.starts_with("start web")));
    assert_eq!((ran.summary.passed, ran.summary.exit_code()), (1, 3));
}

#[derive(Debug, Default)]
struct Keeps {
    stored: Mutex<Vec<usize>>,
}

impl Cache for Keeps {
    fn hash(&self, _place: usize) -> Option<String> {
        None
    }

    fn exclusive(&self, _place: usize) -> bool {
        false
    }

    fn check(&self, _place: usize) -> Checked {
        Checked::Miss(None)
    }

    fn store(&self, _place: usize, log: &[Line], _duration: Duration) -> Saved {
        self.stored.lock().expect("unpoisoned").push(log.len());
        Saved::default()
    }
}

#[test]
fn stores_all_the_output_of_a_task_that_ends_before_its_output_is_read() {
    let dir = repo(&[]);
    let plan = plan(vec![task("a", "flood:12000", &[])]);
    let cache = Arc::new(Keeps::default());
    let mut options = options(&dir, 1);
    options.cache = Some(Arc::clone(&cache) as Arc<dyn Cache>);
    let (_stop, controls) = mpsc::channel();
    let mut stalled = false;
    let summary = run(&plan, &options, &controls, &mut |event: &Event| {
        if matches!(event, Event::Output { .. }) && !std::mem::replace(&mut stalled, true) {
            thread::sleep(Duration::from_secs(1));
        }
    });
    assert_eq!(summary.passed, 1);
    assert_eq!(*cache.stored.lock().expect("unpoisoned"), [12000]);
}

#[cfg(unix)]
#[test]
fn lets_an_interactive_task_handle_an_interrupt_itself() {
    let dir = repo(&[]);
    let mut interactive = task("a", "graceful", &[]);
    interactive.config.interactive = Some(set(true));
    let plan = plan(vec![interactive]);
    let options = options(&dir, 1);
    let (stop, controls) = mpsc::channel();
    let summary = thread::scope(|scope| {
        scope.spawn(|| {
            wait_for(&dir, "start");
            stop.send(Control::Stop).expect("the run listens");
        });
        run(&plan, &options, &controls, &mut |_: &Event| {})
    });
    assert_eq!(summary.exit_code(), 130);
    let log = fs::read_to_string(dir.path().join("log.txt")).expect("the log is readable");
    assert!(log.contains("interrupted"), "{log}");
}

#[test]
fn counts_a_task_that_exits_cleanly_on_an_interrupt_as_stopped() {
    let dir = repo(&[]);
    let plan = plan(vec![task("a", "slow-stop:200", &[])]);
    let options = options(&dir, 1);
    let (stop, controls) = mpsc::channel();
    let mut statuses = Vec::new();
    let summary = thread::scope(|scope| {
        scope.spawn(|| {
            wait_for(&dir, "start");
            stop.send(Control::Stop).expect("the run listens");
        });
        run(&plan, &options, &controls, &mut |event: &Event| {
            if let Event::TaskFinished { status, .. } = event {
                statuses.push(*status);
            }
        })
    });
    assert_eq!(statuses, [Status::Stopped]);
    assert_eq!((summary.passed, summary.skipped), (0, 1));
}
