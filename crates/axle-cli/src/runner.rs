use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::mem;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use axle_cache::{Answer, Http};
use axle_engine::Failed;
use axle_ui::BOLD;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use crate::arguments::RunnerOptions;
use crate::builds::{self, TRIES};
use crate::output::counted;
use crate::settings::{self, variable};

const PROTOCOL: u32 = 1;
const IDLE: Duration = Duration::from_secs(5);
const BEAT: Duration = Duration::from_secs(30);
const OUTPUT: Duration = Duration::from_secs(2);
const CHECK: Duration = Duration::from_millis(200);
const AGENT_ENDS: Duration = Duration::from_secs(15);
const TIMEOUT: Duration = Duration::from_secs(30);
const LONGEST_LINE: usize = 8000;

struct Job {
    id: i64,
    key: String,
    clone: Option<String>,
    token: Option<String>,
    target: String,
    setup: String,
    run: Option<String>,
}

struct Log {
    began: Instant,
    lines: Mutex<Vec<Value>>,
    stop: AtomicBool,
}

struct Step {
    child: Child,
    readers: Vec<JoinHandle<()>>,
}

struct Runner<'a> {
    server: &'a Http,
    name: &'a str,
    url: &'a str,
    team: &'a str,
    folder: &'a Path,
}

impl Job {
    fn of(body: &Value) -> Option<Self> {
        let text = |value: &Value| value.as_str().map(str::to_owned);
        Some(Self {
            id: body["job"].as_i64()?,
            key: text(&body["key"])?,
            clone: text(&body["clone"]["url"]),
            token: text(&body["clone"]["token"]),
            target: text(&body["commit"])
                .or_else(|| text(&body["branch"]))
                .unwrap_or_else(|| "HEAD".to_owned()),
            setup: text(&body["setup"]).unwrap_or_default(),
            run: text(&body["run"]),
        })
    }
}

impl Log {
    fn say(&self, stream: &str, line: &str) {
        let line: String = line.chars().take(LONGEST_LINE).collect();
        axle_ui::line(&line);
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(json!({
                "stream": stream,
                "line": line,
                "atMs": u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX),
            }));
    }

    fn taken(&self) -> Vec<Value> {
        mem::take(&mut *self.lines.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn follow(
        self: &Arc<Self>,
        stream: &'static str,
        pipe: impl Read + Send + 'static,
    ) -> JoinHandle<()> {
        let log = Arc::clone(self);
        thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                log.say(stream, &line);
            }
        })
    }

    fn begin(self: &Arc<Self>, shown: &str, command: &mut Command) -> Option<Step> {
        self.say("stdout", &format!("$ {shown}"));
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(command, 0);
        match command.spawn() {
            Ok(mut child) => {
                let readers = [
                    child.stdout.take().map(|pipe| self.follow("stdout", pipe)),
                    child.stderr.take().map(|pipe| self.follow("stderr", pipe)),
                ];
                Some(Step {
                    child,
                    readers: readers.into_iter().flatten().collect(),
                })
            }
            Err(error) => {
                self.say("stderr", &format!("{shown} couldn't be started: {error}"));
                None
            }
        }
    }

    fn end(&self, mut step: Step, until: Option<Instant>) -> bool {
        let passed = loop {
            match step.child.try_wait() {
                Ok(Some(exit)) => break exit.success(),
                Ok(None) if self.stop.load(Ordering::Relaxed) => break kill(&mut step.child),
                Ok(None) if until.is_some_and(|until| Instant::now() > until) => {
                    break kill(&mut step.child);
                }
                Ok(None) => thread::sleep(CHECK),
                Err(_) => break false,
            }
        };
        for reader in step.readers {
            let _ = reader.join();
        }
        passed
    }

    fn ran(self: &Arc<Self>, shown: &str, command: &mut Command) -> bool {
        self.begin(shown, command)
            .is_some_and(|step| self.end(step, None))
    }
}

fn kill(child: &mut Child) -> bool {
    #[cfg(unix)]
    if let Some(group) = rustix::process::Pid::from_raw(child.id().cast_signed()) {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    #[cfg(windows)]
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .output();
    let _ = child.kill();
    let _ = child.wait();
    false
}

fn refused(what: &str, answer: &Answer) -> Failed {
    let (reason, hint) = match (answer.status, answer.error()) {
        (401, _) => (
            "the server refused the token".to_owned(),
            "Set AXLE_REMOTE_CACHE_TOKEN to a token of the organization whose jobs this machine runs.",
        ),
        (404, None) => (
            "the server doesn't hand out jobs".to_owned(),
            "Check --url: it must be the address of a server that runs pipelines.",
        ),
        (_, Some(reason)) => (
            reason.to_owned(),
            "Use a token that may write, and an Axle as new as the server asks for.",
        ),
        (status, None) => (
            format!("the server answered {status}"),
            "Check --url and the server, then start the runner again.",
        ),
    };
    Failed::new("runner-refused", &format!("{what}: {reason}"), hint)
}

fn git(job: &Job, folder: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command.args(args).current_dir(folder);
    if let Some(token) = &job.token {
        let sign_in = STANDARD.encode(format!("x-access-token:{token}"));
        command
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "http.extraHeader")
            .env(
                "GIT_CONFIG_VALUE_0",
                format!("Authorization: Basic {sign_in}"),
            );
    }
    command
}

fn checked_out(job: &Job, folder: &Path, log: &Arc<Log>) -> bool {
    let Some(url) = &job.clone else {
        log.say(
            "stderr",
            "The pipeline has no address to clone the repository from.",
        );
        return false;
    };
    let steps: [&[&str]; 4] = [
        &["init", "--quiet"],
        &["remote", "add", "origin", url],
        &["fetch", "--quiet", "--depth", "1", "origin", &job.target],
        &["checkout", "--quiet", "--detach", "FETCH_HEAD"],
    ];
    steps.into_iter().all(|args| {
        log.ran(
            &format!("git {}", args.join(" ")),
            &mut git(job, folder, args),
        )
    })
}

impl Runner<'_> {
    fn axle(&self, job: &Job, folder: &Path, args: &[&str]) -> Option<Command> {
        let mut command = Command::new(env::current_exe().ok()?);
        command
            .args(args)
            .current_dir(folder)
            .env(builds::KEY, &job.key)
            .env(settings::REMOTE_URL, self.url)
            .env(settings::REMOTE_TEAM, self.team)
            .env("CI", "true");
        Some(command)
    }

    fn built(&self, job: &Job, folder: &Path, log: &Arc<Log>) -> bool {
        let Some(mut agent) = self.axle(job, folder, &["agent"]) else {
            return false;
        };
        let Some(agent) = log.begin("axle agent", &mut agent) else {
            return false;
        };
        let Some(tasks) = &job.run else {
            return log.end(agent, None);
        };
        let args: Vec<&str> = ["run"]
            .into_iter()
            .chain(tasks.split_whitespace())
            .chain(["--distributed"])
            .collect();
        let started = self
            .axle(job, folder, &args)
            .is_some_and(|mut starter| log.ran(&format!("axle {}", args.join(" ")), &mut starter));
        log.end(agent, Some(Instant::now() + AGENT_ENDS));
        started
    }

    fn beats(&self, job: &Job, log: &Log, done: &mpsc::Receiver<()>) {
        let mut last = Instant::now();
        while done.recv_timeout(OUTPUT) == Err(RecvTimeoutError::Timeout) {
            let lines = log.taken();
            if lines.is_empty() && last.elapsed() < BEAT {
                continue;
            }
            last = Instant::now();
            let answer = self.server.send_json(
                &format!("jobs/{}/beat", job.id),
                &json!({ "runner": self.name, "lines": lines }),
            );
            if answer.is_ok_and(|answer| answer.status == 409 || answer.body["stop"] == true) {
                log.stop.store(true, Ordering::Relaxed);
            }
        }
    }

    fn finish(&self, job: &Job, status: &str, lines: &[Value]) -> Result<(), Failed> {
        let body = json!({ "runner": self.name, "status": status, "lines": lines });
        let mut failures = 0;
        loop {
            match self
                .server
                .send_json(&format!("jobs/{}/finished", job.id), &body)
            {
                Ok(answer) if answer.status == 204 || answer.status == 409 => return Ok(()),
                Ok(answer) if answer.status < 500 || failures + 1 >= TRIES => {
                    return Err(refused("the server didn't take the job's result", &answer));
                }
                Err(failure) if failures + 1 >= TRIES => return Err(builds::lost(&failure)),
                Ok(_) | Err(_) => {
                    failures += 1;
                    thread::sleep(IDLE);
                }
            }
        }
    }

    fn handle(&self, job: &Job) -> Result<(), Failed> {
        let folder = self.folder.join(format!("axle-job-{}", job.id));
        let log = Arc::new(Log {
            began: Instant::now(),
            lines: Mutex::new(Vec::new()),
            stop: AtomicBool::new(false),
        });
        let _ = fs::remove_dir_all(&folder);
        let passed = thread::scope(|scope| {
            let (done, stopped) = mpsc::channel();
            let heard = &log;
            scope.spawn(move || self.beats(job, heard, &stopped));
            let made = fs::create_dir_all(&folder)
                .map_err(|error| log.say("stderr", &format!("No folder for the job: {error}")));
            let passed = made.is_ok()
                && checked_out(job, &folder, &log)
                && (job.setup.is_empty()
                    || log.ran(
                        &job.setup,
                        axle_run::shell(&job.setup, &[]).current_dir(&folder),
                    ))
                && self.built(job, &folder, &log);
            drop(done);
            passed
        });
        let _ = fs::remove_dir_all(&folder);
        let status = if log.stop.load(Ordering::Relaxed) {
            "stopped"
        } else if passed {
            "passed"
        } else {
            "failed"
        };
        axle_ui::line(&format!("Job {BOLD}{}{BOLD:#} {status}.", job.id));
        self.finish(job, status, &log.taken())
    }

    fn work(&self, only: Option<i64>, single: bool) -> Result<String, Failed> {
        let claim = json!({
            "protocol": PROTOCOL,
            "runner": self.name,
            "version": env!("CARGO_PKG_VERSION"),
            "system": format!("{} {}", env::consts::OS, env::consts::ARCH),
            "job": only,
        });
        let one = single || only.is_some();
        let (mut ran, mut failures) = (0, 0);
        loop {
            let answer = match self.server.send_json("runners/claim", &claim) {
                Ok(answer) if answer.status < 500 => answer,
                Ok(answer) if one && failures + 1 >= TRIES => {
                    return Err(refused("the server gave the runner no job", &answer));
                }
                Err(failure) if one && failures + 1 >= TRIES => return Err(builds::lost(&failure)),
                Ok(_) | Err(_) => {
                    failures += 1;
                    thread::sleep(IDLE);
                    continue;
                }
            };
            failures = 0;
            match (answer.status, Job::of(&answer.body)) {
                (200, Some(job)) => {
                    self.handle(&job)?;
                    ran += 1;
                    if one {
                        return Ok(format!("The runner ran {}.", counted(ran, "job")));
                    }
                }
                (200, None) if only.is_some() => {
                    return Ok("That job is no longer waiting for a machine.".to_owned());
                }
                (200, None) => thread::sleep(IDLE),
                _ => return Err(refused("the server gave the runner no job", &answer)),
            }
        }
    }
}

fn joined(options: &RunnerOptions) -> Result<String, Failed> {
    let url = options
        .url
        .clone()
        .or_else(|| variable(settings::REMOTE_URL))
        .ok_or_else(|| {
            Failed::new(
                "runner-needs-a-server",
                &"the runner has no server to take jobs from",
                "Give it the server's address with --url, or set AXLE_REMOTE_CACHE_URL.",
            )
        })?;
    let team = settings::team(options.team.clone(), None)?;
    let server = Http::new(&url, &team, variable(settings::REMOTE_TOKEN), TIMEOUT);
    let name = options.name.clone().unwrap_or_else(|| {
        ["RUNNER_NAME", "HOSTNAME", "COMPUTERNAME"]
            .into_iter()
            .find_map(variable)
            .unwrap_or_else(|| "runner".to_owned())
    });
    let folder = options.dir.clone().unwrap_or_else(env::temp_dir);
    let folder: PathBuf = fs::canonicalize(&folder).unwrap_or(folder);
    axle_ui::line(&format!(
        "Runner {BOLD}{name}{BOLD:#} is waiting for jobs from {url}."
    ));
    Runner {
        server: &server,
        name: &name,
        url: &url,
        team: &team,
        folder: &folder,
    }
    .work(options.job, options.once)
}

pub(crate) fn run(options: &RunnerOptions) -> ExitCode {
    crate::output::finish(joined(options), false)
}
