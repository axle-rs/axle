use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use axle_cache::{Answer, Http, Mode};
use axle_config::{Config, Continue};
use axle_engine::Failed;
use axle_engine::remote::{self, Kind};
use axle_repository::Workspace;
use axle_run::{CacheSource, Control, Event, Observer, Skipped, Status, Stream, Summary};
use axle_task_graph::{Plan, Task, TaskKind};
use serde_json::{Value, json};

use crate::origin;
use crate::settings::{self, variable};

pub(crate) const KEY: &str = "AXLE_BUILD_KEY";
pub(crate) const PROTOCOL: u32 = 1;
pub(crate) const TRIES: u32 = 5;
const POLL: Duration = Duration::from_secs(1);
const NO_AGENT: Duration = Duration::from_mins(10);

pub(crate) struct Build {
    server: Http,
    id: i64,
    pieces: usize,
}

fn pieces(task: &Task, count: usize) -> Vec<(String, Option<String>)> {
    let split = task.config.split.as_ref().is_some_and(|found| found.value);
    if count > 1 && task.requested && split {
        (1..=count)
            .map(|index| {
                let shard = format!("{index}/{count}");
                (format!("{} {shard}", task.id), Some(shard))
            })
            .collect()
    } else {
        vec![(task.id.to_string(), None)]
    }
}

fn merged(parts: &[Value]) -> Value {
    if let [only] = parts {
        return only.clone();
    }
    let any = |status: &str| parts.iter().any(|part| part["status"] == status);
    let status = if any("failed") {
        "failed"
    } else if any("skipped") {
        "skipped"
    } else if parts.iter().all(|part| part["status"] == "cached") {
        "cached"
    } else {
        "passed"
    };
    let events = || {
        parts
            .iter()
            .flat_map(|part| part["events"].as_array().map_or(&[][..], Vec::as_slice))
    };
    let of = |kind: &'static str| events().filter(move |event| event["event"] == kind);
    let started = parts
        .iter()
        .filter_map(|part| part["startedMs"].as_u64())
        .min();
    let finished = parts
        .iter()
        .filter_map(|part| part["finishedMs"].as_u64())
        .max();
    let mut kept: Vec<Value> = of("task-started").take(1).cloned().collect();
    if status == "cached" {
        let saved: u64 = of("cache-hit")
            .filter_map(|hit| hit["savedMs"].as_u64())
            .sum();
        kept.extend(of("cache-hit").take(1).map(|hit| {
            let mut hit = hit.clone();
            hit["savedMs"] = json!(saved);
            hit
        }));
    }
    kept.extend(of("output").cloned());
    kept.push(json!({
        "event": "task-finished",
        "exitCode": of("task-finished")
            .filter_map(|ended| ended["exitCode"].as_i64())
            .find(|code| *code != 0)
            .unwrap_or(0),
        "durationMs": finished.unwrap_or_default().saturating_sub(started.unwrap_or_default()),
    }));
    json!({
        "status": status,
        "startedMs": started,
        "finishedMs": finished,
        "events": kept,
    })
}

#[derive(Default)]
struct Tally {
    passed: usize,
    cached: usize,
    saved: Duration,
    failures: Vec<axle_run::Failure>,
}

pub(crate) fn key(given: Option<&str>) -> Result<String, Failed> {
    let from_ci = || {
        let github = variable("GITHUB_RUN_ID").map(|run| {
            let attempt = variable("GITHUB_RUN_ATTEMPT").unwrap_or_else(|| "1".to_owned());
            format!("github-{run}-{attempt}")
        });
        github
            .or_else(|| variable("CI_PIPELINE_ID").map(|pipeline| format!("gitlab-{pipeline}")))
            .or_else(|| variable("BITBUCKET_PIPELINE_UUID").map(|id| format!("bitbucket-{id}")))
            .or_else(|| variable("BUILD_BUILDID").map(|id| format!("azure-{id}")))
            .or_else(|| variable("BUILDKITE_BUILD_ID").map(|id| format!("buildkite-{id}")))
            .or_else(|| variable("CIRCLE_WORKFLOW_ID").map(|id| format!("circleci-{id}")))
    };
    given
        .map(str::to_owned)
        .or_else(|| variable(KEY))
        .or_else(from_ci)
        .ok_or_else(|| {
            Failed::new(
                "build-key-missing",
                &"the build has no key for the agents to find it by",
                format!("Give the same --build-key to axle run --distributed and to axle agent, or set {KEY}. On GitHub Actions, GitLab CI, Bitbucket Pipelines, Azure Pipelines, Buildkite and CircleCI, Axle uses the run's own id."),
            )
        })
}

fn ci_run() -> Option<String> {
    let github = || {
        Some(format!(
            "{}/{}/actions/runs/{}",
            variable("GITHUB_SERVER_URL")?,
            variable("GITHUB_REPOSITORY")?,
            variable("GITHUB_RUN_ID")?
        ))
    };
    let azure = || {
        Some(format!(
            "{}{}/_build/results?buildId={}",
            variable("SYSTEM_COLLECTIONURI")?,
            variable("SYSTEM_TEAMPROJECT")?,
            variable("BUILD_BUILDID")?
        ))
    };
    github()
        .or_else(|| {
            ["CI_PIPELINE_URL", "BUILDKITE_BUILD_URL", "CIRCLE_BUILD_URL"]
                .into_iter()
                .find_map(variable)
        })
        .or_else(azure)
}

pub(crate) fn server(config: &Config) -> Result<Http, Failed> {
    let mode = Mode {
        read: false,
        write: true,
    };
    settings::place(config, mode)?
        .filter(|found| remote::kind(&found.url.value) == Kind::Server)
        .map(|found| Http::new(&found.url.value, &found.team, found.token, found.timeout))
        .ok_or_else(|| {
            Failed::new(
                "builds-need-a-server",
                &"a distributed build needs a server that hands out its tasks, and none is set up",
                "Set url under [cache.remote] to the address of a server that runs builds, with axle link <url>. A bucket or a folder can't hand out tasks.",
            )
        })
}

pub(crate) fn refused(code: &'static str, what: &str, answer: &Answer) -> Failed {
    let (reason, hint) = match (answer.status, answer.error()) {
        (401, _) => (
            "the server refused the token".to_owned(),
            "Log in with axle login, or set AXLE_REMOTE_CACHE_TOKEN in CI.",
        ),
        (403, Some(reason)) => (
            format!("the server refused the token: {reason}"),
            "Use a token that may write to the cache.",
        ),
        (404, None) => (
            "the server doesn't run builds".to_owned(),
            "Check url under [cache.remote]: axle-server stores cache entries only.",
        ),
        (status, Some(reason)) => (
            format!("the server answered {status}: {reason}"),
            "Check the server and run again.",
        ),
        (status, None) => (
            format!("the server answered {status}"),
            "Check the server and run again.",
        ),
    };
    Failed::new(code, &format!("{what}: {reason}"), hint)
}

pub(crate) fn lost(failure: &axle_cache::Failure) -> Failed {
    Failed::new(
        "build-lost",
        &format!("Axle lost the server that runs the build: {failure}"),
        "Check the network and the server, then start the build again.",
    )
}

pub(crate) fn start(
    workspace: &Workspace,
    config: &Config,
    plan: &Plan,
    command: &str,
    given: Option<&str>,
    split: usize,
    continue_mode: Continue,
) -> Result<(Build, Option<String>), Failed> {
    let stays = plan
        .tasks
        .iter()
        .find(|task| task.kind == TaskKind::LongRunning || task.config.interactive());
    if let Some(task) = stays {
        return Err(Failed::new(
            "task-cannot-be-distributed",
            &format!(
                "{} keeps running or needs the terminal, so an agent can't run it",
                task.id
            ),
            "Run it without --distributed, or leave it out of this build.",
        ));
    }
    let server = server(config)?;
    let tasks: Vec<Value> = plan
        .tasks
        .iter()
        .flat_map(|task| {
            let waits_for: Vec<String> = task
                .waits_for
                .iter()
                .flat_map(|place| pieces(&plan.tasks[*place], split))
                .map(|(name, _)| name)
                .collect();
            pieces(task, split).into_iter().map(move |(name, shard)| {
                let mut piece = json!({ "task": name, "waitsFor": waits_for });
                if let Some(shard) = shard {
                    piece["shard"] = json!(shard);
                }
                piece
            })
        })
        .collect();
    let mut body = origin::find(&workspace.root, variable, settings::in_ci());
    body["protocol"] = json!(PROTOCOL);
    body["key"] = json!(key(given)?);
    body["command"] = json!(command);
    body["ciUrl"] = json!(ci_run());
    body["keepGoing"] = json!(continue_mode != Continue::Never);
    body["tasks"] = json!(tasks);
    let answer = server.send_json("builds", &body).map_err(|failure| {
        Failed::new(
            "build-not-started",
            &format!("Axle couldn't start the build: {failure}"),
            "Check url under [cache.remote] and the network.",
        )
    })?;
    match (answer.status, answer.body["id"].as_i64()) {
        (201, Some(id)) => Ok((
            Build {
                server,
                id,
                pieces: split,
            },
            answer.body["url"].as_str().map(str::to_owned),
        )),
        (409, _) => Err(Failed::new(
            "build-not-started",
            &"Axle couldn't start the build: one with this key already exists",
            "A key names one build. Run the CI job again as a new attempt, or give another --build-key.",
        )),
        _ => Err(refused(
            "build-not-started",
            "Axle couldn't start the build",
            &answer,
        )),
    }
}

fn milliseconds(value: &Value) -> Duration {
    Duration::from_millis(value.as_u64().unwrap_or_default())
}

fn replay(place: usize, task: &Value, observer: &mut dyn Observer, tally: &mut Tally, plan: &Plan) {
    let name = plan.tasks[place].id.to_string();
    let events: &[Value] = task["events"].as_array().map_or(&[], Vec::as_slice);
    let of = |kind: &str| events.iter().find(|event| event["event"] == kind);
    if task["status"] == "skipped" {
        observer.event(&Event::TaskSkipped {
            place,
            task: name,
            reason: Skipped::DependencyFailed,
        });
        return;
    }
    let finished = milliseconds(&task["finishedMs"]);
    let started = milliseconds(&task["startedMs"]);
    observer.event(&Event::TaskStarted {
        place,
        at: started,
        task: name.clone(),
        hash: of("task-started").and_then(|event| event["hash"].as_str().map(str::to_owned)),
    });
    for event in events {
        match event["event"].as_str() {
            Some("cache-hit") => {
                let saved = milliseconds(&event["savedMs"]);
                tally.saved += saved;
                observer.event(&Event::CacheHit {
                    place,
                    task: name.clone(),
                    hash: event["hash"].as_str().unwrap_or_default().to_owned(),
                    saved,
                    source: if event["source"] == "local" {
                        CacheSource::Local
                    } else {
                        CacheSource::Remote
                    },
                });
            }
            Some("output") => observer.event(&Event::Output {
                place,
                task: name.clone(),
                stream: if event["stream"] == "stderr" {
                    Stream::Stderr
                } else {
                    Stream::Stdout
                },
                line: event["line"]
                    .as_str()
                    .unwrap_or_default()
                    .as_bytes()
                    .to_vec(),
            }),
            _ => {}
        }
    }
    let ended = of("task-finished");
    let exit_code = ended
        .and_then(|event| event["exitCode"].as_i64())
        .and_then(|code| i32::try_from(code).ok());
    let status = match task["status"].as_str() {
        Some("passed") => Status::Passed,
        Some("cached") => Status::Cached,
        _ => Status::Failed,
    };
    match status {
        Status::Cached => tally.cached += 1,
        Status::Failed => tally.failures.push(axle_run::Failure {
            task: plan.tasks[place].id.clone(),
            exit_code: exit_code.filter(|code| *code != 0).unwrap_or(1),
        }),
        Status::Passed | Status::Stopped => {}
    }
    if status != Status::Failed {
        tally.passed += 1;
    }
    observer.event(&Event::TaskFinished {
        place,
        at: finished,
        task: name,
        status,
        exit_code,
        duration: ended.map_or_else(
            || finished.saturating_sub(started),
            |event| milliseconds(&event["durationMs"]),
        ),
    });
}

impl Build {
    pub(crate) fn id(&self) -> i64 {
        self.id
    }

    fn stop(&self) {
        let _ = self
            .server
            .send_json(&format!("builds/{}/stop", self.id), &json!({}));
    }

    fn finished(&self, after: i64, failures: &mut u32) -> Result<Option<Value>, Failed> {
        let read = self.server.read_json(
            &format!("builds/{}/finished", self.id),
            &[("after", after.to_string())],
        );
        match read {
            Ok(answer) if answer.status == 200 => {
                *failures = 0;
                Ok(Some(answer.body))
            }
            Ok(answer) if answer.status < 500 => {
                Err(refused("build-lost", "Axle lost the build", &answer))
            }
            Ok(_) | Err(_) if *failures + 1 < TRIES => {
                *failures += 1;
                Ok(None)
            }
            Ok(answer) => Err(refused("build-lost", "Axle lost the build", &answer)),
            Err(failure) => Err(lost(&failure)),
        }
    }

    pub(crate) fn run(
        &self,
        plan: &Plan,
        controls: &Receiver<Control>,
        observer: &mut dyn Observer,
    ) -> Result<Summary, Failed> {
        let places: HashMap<String, usize> = plan
            .tasks
            .iter()
            .enumerate()
            .flat_map(|(place, task)| {
                pieces(task, self.pieces)
                    .into_iter()
                    .map(move |(name, _)| (name, place))
            })
            .collect();
        let mut parts: Vec<Vec<Value>> = vec![Vec::new(); plan.tasks.len()];
        let began = Instant::now();
        let (mut after, mut failures, mut interrupted) = (0, 0, false);
        let mut tally = Tally::default();
        let mut seen = vec![false; plan.tasks.len()];
        observer.event(&Event::RunStarted {
            protocol: axle_run::PROTOCOL,
            tasks: plan.tasks.len(),
            concurrency: 1,
        });
        loop {
            if !interrupted && matches!(controls.try_recv(), Ok(Control::Stop | Control::Cancel)) {
                self.stop();
                interrupted = true;
            }
            if let Some(answer) = self.finished(after, &mut failures)? {
                for task in answer["tasks"].as_array().map_or(&[][..], Vec::as_slice) {
                    after = task["order"].as_i64().unwrap_or(after);
                    let Some(place) = task["task"].as_str().and_then(|name| places.get(name))
                    else {
                        continue;
                    };
                    parts[*place].push(task.clone());
                    if parts[*place].len() == pieces(&plan.tasks[*place], self.pieces).len() {
                        seen[*place] = true;
                        let whole = merged(&parts[*place]);
                        replay(*place, &whole, observer, &mut tally, plan);
                    }
                }
                if answer["status"] != "running" {
                    interrupted |= answer["status"] == "stopped";
                    break;
                }
                if answer["agents"] == 0 && began.elapsed() > NO_AGENT {
                    self.stop();
                    return Err(Failed::new(
                        "no-agent-joined",
                        &"no agent joined the build within 10 minutes",
                        "Start axle agent in other CI jobs with the same key, token and [cache.remote] as this one.",
                    ));
                }
            }
            observer.idle();
            thread::sleep(POLL);
        }
        for (place, task) in plan.tasks.iter().enumerate() {
            if !seen[place] {
                observer.event(&Event::TaskSkipped {
                    place,
                    task: task.id.to_string(),
                    reason: Skipped::Stopped,
                });
            }
        }
        let summary = Summary {
            passed: tally.passed,
            cached: tally.cached,
            saved: tally.saved,
            failed: tally.failures.len(),
            skipped: plan.tasks.len() - tally.passed - tally.failures.len(),
            duration: began.elapsed(),
            failures: tally.failures,
            interrupted,
        };
        observer.event(&Event::RunFinished {
            passed: summary.passed,
            cached: summary.cached,
            failed: summary.failed,
            skipped: summary.skipped,
            duration: summary.duration,
        });
        Ok(summary)
    }
}
