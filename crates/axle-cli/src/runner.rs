use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::mem;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use axle_cache::{Answer, Http};
use axle_config::Ci;
use axle_engine::Failed;
use axle_ui::BOLD;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use sysinfo::System;

use crate::arguments::RunnerOptions;
use crate::builds::{self, TRIES};
use crate::origin;
use crate::output::counted;
use crate::settings::{self, variable};

const PROTOCOL: u32 = 1;
const IDLE: Duration = Duration::from_secs(5);
const BEAT: Duration = Duration::from_secs(30);
const OUTPUT: Duration = Duration::from_secs(2);
const SAMPLE: Duration = Duration::from_secs(5);
const CHECK: Duration = Duration::from_millis(200);
const AGENT_ENDS: Duration = Duration::from_secs(15);
const TIMEOUT: Duration = Duration::from_secs(30);
const LONGEST_LINE: usize = 8000;

struct Job {
    id: i64,
    key: String,
    clone: Option<String>,
    token: Option<String>,
    cache: Option<String>,
    repository: Option<String>,
    only: Vec<String>,
    target: String,
    first: bool,
}

struct Log {
    began: Instant,
    lines: Mutex<Vec<Value>>,
    usage: Mutex<Vec<Value>>,
    stop: AtomicBool,
    spoke: AtomicU64,
    silence: AtomicU64,
}

struct Meter {
    system: Option<System>,
    read: Instant,
}

impl Meter {
    fn new() -> Self {
        let mut system = System::new().ok();
        if let Some(system) = &mut system {
            system.refresh_cpu_usage();
            system.refresh_memory();
        }
        Self {
            system,
            read: Instant::now(),
        }
    }

    fn sample(&mut self, began: Instant) -> Option<Value> {
        let system = self.system.as_mut()?;
        system.refresh_cpu_usage();
        system.refresh_memory();
        self.read = Instant::now();
        let cpu = f64::from(system.global_cpu_usage());
        Some(json!({
            "atMs": u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX),
            "cpu": if cpu.is_finite() { (cpu * 10.0).round() / 10.0 } else { 0.0 },
            "memory": system.used_memory(),
            "memoryTotal": system.total_memory(),
            "cores": system.cpus().len(),
        }))
    }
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
            cache: text(&body["cacheToken"]),
            repository: text(&body["repository"]),
            only: body["only"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(text)
                .collect(),
            target: text(&body["commit"])
                .or_else(|| text(&body["branch"]))
                .unwrap_or_else(|| "HEAD".to_owned()),
            first: body["first"] == true,
        })
    }
}

impl Log {
    fn passed(&self) -> u64 {
        u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn silent(&self) -> Option<Duration> {
        let most = self.silence.load(Ordering::Relaxed);
        let quiet = self
            .passed()
            .saturating_sub(self.spoke.load(Ordering::Relaxed));
        (most > 0 && quiet > most).then(|| Duration::from_millis(most))
    }

    fn say(&self, stream: &str, line: &str) {
        let line: String = line.chars().take(LONGEST_LINE).collect();
        axle_ui::line(&line);
        self.spoke.store(self.passed(), Ordering::Relaxed);
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(json!({
                "stream": stream,
                "line": line,
                "atMs": self.passed(),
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

    fn end(&self, mut step: Step, until: Option<Instant>, watched: bool) -> bool {
        let passed = loop {
            match step.child.try_wait() {
                Ok(Some(exit)) => break exit.success(),
                Ok(None) if self.stop.load(Ordering::Relaxed) => break kill(&mut step.child),
                Ok(None) if watched && self.silent().is_some() => {
                    let most = self.silent().unwrap_or_default();
                    let failed = Failed::new(
                        "build-went-silent",
                        &format!(
                            "nothing was printed for {}, so the command was stopped",
                            axle_config::Timeout(most)
                        ),
                        "Find why it hangs, or raise silence under [ci] in axle.toml.",
                    );
                    kill(&mut step.child);
                    self.say("stderr", &format!("error: {}", failed.message));
                    self.say("stderr", &format!("hint: {}", failed.hint));
                    break false;
                }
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
            .is_some_and(|step| self.end(step, None, true))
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
            "Check --url: it must be the address of a server that builds repositories.",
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
            "The server gave no address to clone the repository from.",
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
            .env("CI", "true")
            .envs(
                job.cache
                    .iter()
                    .map(|token| (settings::REMOTE_TOKEN, token)),
            )
            .envs(job.repository.iter().map(|name| (origin::REPOSITORY, name)));
        Some(command)
    }

    fn surveyed(&self, job: &Job, folder: &Path, log: &Log) -> bool {
        let read = |args: &[&str]| {
            self.axle(job, folder, args)
                .and_then(|mut command| {
                    command
                        .stdin(Stdio::null())
                        .stderr(Stdio::null())
                        .output()
                        .ok()
                })
                .and_then(|output| serde_json::from_slice::<Value>(&output.stdout).ok())
                .unwrap_or(Value::Null)
        };
        let boundaries = read(&["boundaries", "--json"]);
        let graph = read(&["graph", "--format", "json"]);
        if boundaries.is_null() && graph.is_null() {
            return true;
        }
        let answer = self.server.send_json(
            &format!("jobs/{}/survey", job.id),
            &json!({ "runner": self.name, "boundaries": boundaries, "graph": graph }),
        );
        let Ok(answer) = answer else {
            return true;
        };
        if answer.status != 200 || answer.body["fail"] != true {
            return true;
        }
        let problems = answer.body["problems"].as_array();
        let count = answer.body["count"]
            .as_u64()
            .unwrap_or_else(|| problems.map_or(0, Vec::len) as u64);
        let failed = Failed::new(
            "rules-broken",
            &format!(
                "this build breaks {count} of the organization's enforced {}",
                if count == 1 { "rule" } else { "rules" }
            ),
            "Fix what is listed above, or ask an owner of the organization to change the rule.",
        );
        for problem in problems.into_iter().flatten().filter_map(Value::as_str) {
            log.say("stderr", problem);
        }
        log.say("stderr", &format!("error: {}", failed.message));
        log.say("stderr", &format!("hint: {}", failed.hint));
        false
    }

    fn agreed(&self, job: &Job, ci: &Ci, log: &Log) -> bool {
        let plan = json!({
            "runner": self.name,
            "setup": ci.setup.as_deref().unwrap_or_default(),
            "prepare": ci.prepare,
            "size": ci.size,
            "image": ci.image,
            "tasks": ci.tasks.join(" "),
            "after": ci.after,
            "machines": ci.machines,
            "pools": ci.pools.iter().map(|pool| json!({
                "name": pool.name,
                "machines": pool.machines,
                "size": pool.size,
                "image": pool.image,
                "tasks": pool.tasks,
            })).collect::<Vec<_>>(),
            "branches": ci.branches,
            "pullRequests": ci.pull_requests,
        });
        match self
            .server
            .send_json(&format!("jobs/{}/plan", job.id), &plan)
        {
            Ok(answer) if answer.status == 200 && answer.body["run"] == true => true,
            Ok(answer) if answer.status == 200 => {
                log.say(
                    "stdout",
                    answer.body["reason"]
                        .as_str()
                        .unwrap_or("The server doesn't build this."),
                );
                log.stop.store(true, Ordering::Relaxed);
                false
            }
            Ok(answer) => {
                let reason = answer
                    .error()
                    .map_or_else(|| format!("it answered {}", answer.status), str::to_owned);
                log.say(
                    "stderr",
                    &format!("The server didn't take the [ci] section of axle.toml: {reason}"),
                );
                false
            }
            Err(_) => {
                log.say(
                    "stderr",
                    "The server couldn't be reached with the build's plan.",
                );
                false
            }
        }
    }

    fn followed(&self, job: &Job, folder: &Path, log: &Arc<Log>) -> bool {
        let ci = match axle_config::read_ci(folder) {
            Ok(Some(ci)) if !ci.tasks.is_empty() => ci,
            Ok(_) => {
                let failed = Failed::new(
                    "no-ci-section",
                    &"axle.toml has no [ci] section that names tasks, so there is nothing to build",
                    "Add [ci] with the tasks to run to the root axle.toml, then push again.",
                );
                log.say("stderr", &format!("error: {}", failed.message));
                log.say("stderr", &format!("hint: {}", failed.hint));
                return false;
            }
            Err(error) => {
                log.say("stderr", &error.to_string());
                return false;
            }
        };
        log.silence.store(
            ci.silence.map_or(0, |most| {
                u64::try_from(most.as_millis()).unwrap_or(u64::MAX)
            }),
            Ordering::Relaxed,
        );
        let shell = |line: &str| {
            let mut command = axle_run::shell(line, &[]);
            command
                .current_dir(folder)
                .env("CI", "true")
                .envs(
                    job.cache
                        .iter()
                        .map(|token| (settings::REMOTE_TOKEN, token)),
                )
                .envs(job.repository.iter().map(|name| (origin::REPOSITORY, name)))
                .envs(&ci.env);
            command
        };
        let command = |line: &str| log.ran(line, &mut shell(line));
        let prepared = || {
            let steps: Vec<Option<Step>> = ci
                .prepare
                .iter()
                .map(|line| log.begin(line, &mut shell(line)))
                .collect();
            let passed: Vec<bool> = steps
                .into_iter()
                .map(|step| step.is_some_and(|step| log.end(step, None, true)))
                .collect();
            passed.into_iter().all(|passed| passed)
        };
        let ready = (!job.first || self.agreed(job, &ci, log))
            && prepared()
            && ci.setup.as_deref().is_none_or(command);
        ready
            && (!job.first || self.surveyed(job, folder, log))
            && self.built(job, folder, &ci, log)
            && (!job.first || ci.after.iter().all(|line| command(line)))
    }

    fn built(&self, job: &Job, folder: &Path, ci: &Ci, log: &Arc<Log>) -> bool {
        let takes: Vec<&str> = ["agent", "--name", self.name]
            .into_iter()
            .chain(job.only.iter().flat_map(|task| ["--only", task.as_str()]))
            .collect();
        let Some(mut agent) = self.axle(job, folder, &takes) else {
            return false;
        };
        let Some(agent) = log.begin("axle agent", agent.envs(&ci.env)) else {
            return false;
        };
        if !job.first {
            return log.end(agent, None, false);
        }
        let args: Vec<&str> = ["run"]
            .into_iter()
            .chain(ci.tasks.iter().map(String::as_str))
            .chain(["--distributed"])
            .collect();
        let started = self.axle(job, folder, &args).is_some_and(|mut starter| {
            log.ran(&format!("axle {}", args.join(" ")), starter.envs(&ci.env))
        });
        log.end(agent, Some(Instant::now() + AGENT_ENDS), false);
        started
    }

    fn beats(&self, job: &Job, log: &Log, done: &mpsc::Receiver<()>) {
        let mut last = Instant::now();
        let mut meter = Meter::new();
        let mut usage = Vec::new();
        while done.recv_timeout(OUTPUT) == Err(RecvTimeoutError::Timeout) {
            if meter.read.elapsed() >= SAMPLE {
                usage.extend(meter.sample(log.began));
            }
            let lines = log.taken();
            if lines.is_empty() && last.elapsed() < BEAT {
                continue;
            }
            last = Instant::now();
            let answer = self.server.send_json(
                &format!("jobs/{}/beat", job.id),
                &json!({ "runner": self.name, "lines": lines, "usage": mem::take(&mut usage) }),
            );
            if answer.is_ok_and(|answer| answer.status == 409 || answer.body["stop"] == true) {
                log.stop.store(true, Ordering::Relaxed);
            }
        }
        usage.extend(meter.sample(log.began));
        *log.usage.lock().unwrap_or_else(PoisonError::into_inner) = usage;
    }

    fn finish(&self, job: &Job, status: &str, log: &Log) -> Result<(), Failed> {
        let usage = mem::take(&mut *log.usage.lock().unwrap_or_else(PoisonError::into_inner));
        let body = json!({
            "runner": self.name,
            "status": status,
            "lines": log.taken(),
            "usage": usage,
        });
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
            usage: Mutex::new(Vec::new()),
            spoke: AtomicU64::new(0),
            silence: AtomicU64::new(0),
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
                && self.followed(job, &folder, &log);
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
        self.finish(job, status, &log)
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
