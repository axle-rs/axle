use std::env;
use std::io::{BufRead, BufReader, Read};
use std::mem;
use std::path::Path;
use std::process::{self, Command, ExitCode, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use axle_cache::Http;
use axle_engine::Failed;
use axle_ui::{BOLD, DIM};
use serde_json::{Value, json};

use crate::arguments::AgentOptions;
use crate::builds::{self, PROTOCOL, TRIES};
use crate::output::counted;
use crate::repository::{self, Plugins};
use crate::settings::{self, variable};

const BEAT: Duration = Duration::from_secs(30);
const OUTPUT: Duration = Duration::from_secs(2);
const NOT_YET: Duration = Duration::from_secs(2);
const NOTHING_READY: Duration = Duration::from_secs(1);
const KEPT: [&str; 4] = ["task-started", "cache-hit", "output", "task-finished"];
const LARGEST_OUTPUT: usize = 1024 * 1024;

struct Agent<'a> {
    server: &'a Http,
    root: &'a Path,
    key: &'a str,
    name: &'a str,
    wait: Duration,
    only: &'a [String],
}

struct Ran {
    status: &'static str,
    events: Vec<Value>,
}

fn name(given: Option<&str>) -> String {
    given.map_or_else(
        || {
            let host = ["RUNNER_NAME", "HOSTNAME", "COMPUTERNAME"]
                .into_iter()
                .find_map(variable)
                .unwrap_or_else(|| "agent".to_owned());
            format!("{host}-{}", process::id())
        },
        str::to_owned,
    )
}

fn output(task: &str, line: &str) -> Value {
    json!({ "event": "output", "task": task, "stream": "stderr", "line": line })
}

impl Agent<'_> {
    fn beats(
        &self,
        build: i64,
        task: &str,
        done: &mpsc::Receiver<()>,
        printed: &Mutex<Vec<Value>>,
    ) {
        let mut last = Instant::now();
        while done.recv_timeout(OUTPUT) == Err(RecvTimeoutError::Timeout) {
            let events = mem::take(&mut *printed.lock().unwrap_or_else(PoisonError::into_inner));
            if events.is_empty() && last.elapsed() < BEAT {
                continue;
            }
            last = Instant::now();
            let _ = self.server.send_json(
                &format!("builds/{build}/beat"),
                &json!({ "agent": self.name, "task": task, "events": events }),
            );
        }
    }

    fn started(&self, task: &str, shard: Option<&str>) -> Result<process::Child, Failed> {
        let failed = |error: std::io::Error| {
            Failed::new(
                "agent-could-not-run",
                &format!("the agent couldn't start axle run for {task}: {error}"),
                "Check that axle is installed where the agent runs.",
            )
        };
        Command::new(env::current_exe().map_err(failed)?)
            .args(["run", task, "--json"])
            .args(shard.into_iter().flat_map(|shard| ["--shard", shard]))
            .current_dir(self.root)
            .env(settings::REPORTS, "false")
            .env_remove(builds::KEY)
            .env_remove(settings::SHARD)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)
    }

    fn ran(
        &self,
        task: &str,
        shard: Option<&str>,
        printed: &Mutex<Vec<Value>>,
    ) -> Result<Ran, Failed> {
        let began = Instant::now();
        let mut child = self.started(task, shard)?;
        let errors = child.stderr.take();
        let lines = child.stdout.take();
        let (mut events, mut problems) = (Vec::new(), Vec::new());
        let (mut status, mut kept) = (None, 0);
        let said = thread::scope(|scope| {
            let said = scope.spawn(move || {
                let mut text = String::new();
                if let Some(mut errors) = errors {
                    let _ = errors.read_to_string(&mut text);
                }
                text
            });
            for line in lines
                .into_iter()
                .flat_map(|lines| BufReader::new(lines).lines())
            {
                let Ok(mut event) = line
                    .map_err(drop)
                    .and_then(|line| serde_json::from_str::<Value>(&line).map_err(drop))
                else {
                    continue;
                };
                let kind = event["event"].as_str().unwrap_or_default().to_owned();
                if kind == "error" {
                    problems.extend(
                        [&event["message"], &event["hint"]]
                            .into_iter()
                            .filter_map(|text| text.as_str().map(str::to_owned)),
                    );
                }
                if event["task"] != task || !KEPT.contains(&kind.as_str()) {
                    continue;
                }
                if kind == "task-finished" {
                    status = Some(match event["status"].as_str() {
                        Some("passed") => "passed",
                        Some("cached") => "cached",
                        _ => "failed",
                    });
                }
                if kind == "output" {
                    kept += event["line"].as_str().map_or(0, str::len);
                    if kept > LARGEST_OUTPUT {
                        continue;
                    }
                    event["atMs"] =
                        json!(u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX));
                    printed
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(event.clone());
                }
                events.push(event);
            }
            said.join().unwrap_or_default()
        });
        let code = child.wait().ok().and_then(|exit| exit.code());
        if kept > LARGEST_OUTPUT {
            events.push(output(task, "The rest of the output was left out."));
        }
        let empty = shard.is_some() && status.is_none() && code == Some(0);
        let status = status.unwrap_or_else(|| {
            if empty {
                events.push(json!({
                    "event": "task-finished",
                    "task": task,
                    "status": "passed",
                    "exitCode": 0,
                    "durationMs": 0,
                }));
                return "passed";
            }
            events.extend(
                problems
                    .iter()
                    .map(String::as_str)
                    .chain(said.lines())
                    .map(|line| output(task, line)),
            );
            events.push(json!({
                "event": "task-finished",
                "task": task,
                "status": "failed",
                "exitCode": code,
                "durationMs": u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX),
            }));
            "failed"
        });
        Ok(Ran { status, events })
    }

    fn handle(&self, build: i64, piece: &str, shard: Option<&str>) -> Result<(), Failed> {
        let task = shard
            .and_then(|shard| piece.strip_suffix(shard))
            .map_or(piece, str::trim_end);
        let began = Instant::now();
        let (done, stopped) = mpsc::channel();
        let printed = Mutex::new(Vec::new());
        let ran = thread::scope(|scope| {
            let printed = &printed;
            scope.spawn(move || self.beats(build, piece, &stopped, printed));
            let ran = self.ran(task, shard, printed);
            drop(done);
            ran
        })?;
        axle_ui::line(&format!(
            "{BOLD}{piece}{BOLD:#} {} {DIM}in {}{DIM:#}",
            ran.status,
            axle_ui::duration(began.elapsed())
        ));
        let body = json!({
            "agent": self.name,
            "task": piece,
            "status": ran.status,
            "events": ran.events,
        });
        let mut failures = 0;
        loop {
            match self
                .server
                .send_json(&format!("builds/{build}/finished"), &body)
            {
                Ok(answer) if answer.status == 204 || answer.status == 409 => return Ok(()),
                Ok(answer) if answer.status < 500 => {
                    return Err(builds::refused(
                        "build-lost",
                        "the server didn't take the task's result",
                        &answer,
                    ));
                }
                Ok(_) | Err(_) if failures + 1 < TRIES => {
                    failures += 1;
                    thread::sleep(NOT_YET);
                }
                Ok(answer) => {
                    return Err(builds::refused(
                        "build-lost",
                        "the server didn't take the task's result",
                        &answer,
                    ));
                }
                Err(failure) => return Err(builds::lost(&failure)),
            }
        }
    }

    fn work(&self) -> Result<(usize, String), Failed> {
        let began = Instant::now();
        let claim = json!({
            "protocol": PROTOCOL, "key": self.key, "agent": self.name, "only": self.only,
        });
        let (mut ran, mut failures) = (0, 0);
        loop {
            let answer = match self.server.send_json("builds/claim", &claim) {
                Ok(answer) if answer.status < 500 => answer,
                Ok(_) | Err(_) if failures + 1 < TRIES => {
                    failures += 1;
                    thread::sleep(NOT_YET);
                    continue;
                }
                Ok(answer) => {
                    return Err(builds::refused(
                        "build-lost",
                        "the server gave the agent no task",
                        &answer,
                    ));
                }
                Err(failure) => return Err(builds::lost(&failure)),
            };
            failures = 0;
            let build = answer.body["build"].as_i64();
            match (answer.status, build, answer.body["task"].as_str()) {
                (200, Some(build), Some(task)) => {
                    self.handle(build, task, answer.body["shard"].as_str())?;
                    ran += 1;
                }
                (200, Some(_), None) if answer.body["done"] == true => {
                    let status = answer.body["status"].as_str().unwrap_or("finished");
                    return Ok((ran, status.to_owned()));
                }
                (200, Some(_), None) => thread::sleep(NOTHING_READY),
                (404, _, _) if answer.error().is_some() => {
                    if began.elapsed() > self.wait {
                        return Err(Failed::new(
                            "build-not-found",
                            &format!(
                                "no build with the key {} started within {}",
                                self.key,
                                axle_ui::duration(self.wait)
                            ),
                            "Check that axle run --distributed runs in the same CI run, with the same key and [cache.remote]. A longer --wait gives it more time.",
                        ));
                    }
                    thread::sleep(NOT_YET);
                }
                _ => {
                    return Err(builds::refused(
                        "build-lost",
                        "the server gave the agent no task",
                        &answer,
                    ));
                }
            }
        }
    }
}

fn joined(options: &AgentOptions) -> Result<String, Failed> {
    let (workspace, config) = repository::configured(Plugins::Optional)?;
    let server = builds::server(&config)?;
    let key = builds::key(options.key.as_deref())?;
    let name = name(options.name.as_deref());
    let agent = Agent {
        server: &server,
        root: &workspace.root,
        key: &key,
        name: &name,
        wait: Duration::from_secs(options.wait),
        only: &options.only,
    };
    axle_ui::line(&format!(
        "Agent {BOLD}{name}{BOLD:#} is waiting for the build {BOLD}{key}{BOLD:#}."
    ));
    let worked: Vec<Result<(usize, String), Failed>> = thread::scope(|scope| {
        let workers: Vec<_> = (0..options.parallel.get())
            .map(|_| scope.spawn(|| agent.work()))
            .collect();
        workers
            .into_iter()
            .filter_map(|worker| worker.join().ok())
            .collect()
    });
    let (mut ran, mut status) = (0, String::new());
    for worked in worked {
        let (tasks, ended) = worked?;
        ran += tasks;
        status = ended;
    }
    Ok(format!(
        "The build {status}. This agent ran {}.",
        counted(ran, "task")
    ))
}

pub(crate) fn run(options: &AgentOptions) -> ExitCode {
    crate::output::finish(joined(options), false)
}
