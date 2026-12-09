use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::error::Error;
use crate::manifest::Manifest;

const KEPT_LINES: usize = 20;
const SHOWN_CHARACTERS: usize = 200;
const GOODBYE: Duration = Duration::from_secs(2);
const DRAIN: Duration = Duration::from_millis(200);
const POLL: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub(crate) struct Connection {
    plugin: String,
    child: Child,
    stdin: Option<Sender<String>>,
    lines: Receiver<String>,
    errors: Arc<Mutex<Vec<String>>>,
    reader: Option<JoinHandle<()>>,
    timeout: Duration,
    next: u64,
}

fn program(folder: &Path, name: &str) -> Option<PathBuf> {
    if name.contains(['/', '\\']) {
        Some(folder.join(name))
    } else {
        which::which(name).ok()
    }
}

fn shortened(text: &str) -> String {
    let mut shown: String = text.chars().take(SHOWN_CHARACTERS).collect();
    if shown.len() < text.len() {
        shown.push('…');
    }
    shown
}

impl Connection {
    pub(crate) fn start(
        plugin: &str,
        manifest: &Manifest,
        folder: &Path,
        timeout: Duration,
    ) -> Result<Self, Error> {
        let Some(name) = manifest.command.first() else {
            return Err(Error::BadManifest {
                plugin: plugin.to_owned(),
                reason: "it ships only generators, and has no command to run".to_owned(),
            });
        };
        let could_not_start = |reason: String| Error::CouldNotStart {
            plugin: plugin.to_owned(),
            command: name.clone(),
            reason,
        };
        let path = program(folder, name)
            .ok_or_else(|| could_not_start("it isn't on the PATH".to_owned()))?;
        let mut command = Command::new(path);
        command
            .args(&manifest.command[1..])
            .current_dir(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command
            .spawn()
            .map_err(|error| could_not_start(error.to_string()))?;
        let (sender, lines) = mpsc::channel();
        if let Some(stdout) = child.stdout.take() {
            thread::spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if sender.send(line).is_err() {
                        break;
                    }
                }
            });
        }
        let errors = Arc::new(Mutex::new(Vec::new()));
        let reader = child.stderr.take().map(|stderr| {
            let kept = Arc::clone(&errors);
            thread::spawn(move || keep(stderr, &kept))
        });
        Ok(Self {
            plugin: plugin.to_owned(),
            stdin: child.stdin.take().map(writer),
            child,
            lines,
            errors,
            reader,
            timeout,
            next: 0,
        })
    }

    fn end(&mut self) -> String {
        kill(&mut self.child);
        if let Some(reader) = self.reader.take() {
            let deadline = Instant::now() + DRAIN;
            while !reader.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
        }
        self.errors
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .join("\n")
    }

    fn stopped(&mut self, doing: &str) -> Error {
        Error::Stopped {
            plugin: self.plugin.clone(),
            doing: doing.to_owned(),
            output: self.end(),
        }
    }

    fn send(&self, message: &Value) -> bool {
        let mut line = message.to_string();
        line.push('\n');
        self.stdin
            .as_ref()
            .is_some_and(|stdin| stdin.send(line).is_ok())
    }

    pub(crate) fn notify(&self, method: &str, params: impl Serialize) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    pub(crate) fn request<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: impl Serialize,
        doing: &str,
    ) -> Result<T, Error> {
        let limit = self.timeout;
        self.exchange(method, params, doing, Some(limit), &mut |_, _| {}, &|| {
            false
        })
    }

    pub(crate) fn exchange<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: impl Serialize,
        doing: &str,
        limit: Option<Duration>,
        heard: &mut dyn FnMut(&str, Value),
        stopped: &dyn Fn() -> bool,
    ) -> Result<T, Error> {
        self.next += 1;
        let id = self.next;
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if !self.send(&message) {
            return Err(self.stopped(doing));
        }
        let deadline = limit.map(|limit| Instant::now() + limit);
        let plugin = self.plugin.clone();
        let bad = |reason: String| Error::BadAnswer {
            plugin: plugin.clone(),
            doing: doing.to_owned(),
            reason,
        };
        loop {
            let line = self.next_line(deadline, doing, stopped)?;
            if line.trim().is_empty() {
                continue;
            }
            let Ok(Value::Object(mut answer)) = serde_json::from_str::<Value>(&line) else {
                return Err(bad(format!(
                    "it printed something that isn't a JSON-RPC message: {}",
                    shortened(&line)
                )));
            };
            if !answer.contains_key("id") {
                if let Some(Value::String(name)) = answer.remove("method") {
                    heard(&name, answer.remove("params").unwrap_or(Value::Null));
                }
                continue;
            }
            let unparsed = answer.get("id") == Some(&Value::Null) && answer.contains_key("error");
            if answer.get("id").and_then(Value::as_u64) != Some(id) && !unparsed {
                continue;
            }
            if let Some(error) = answer.remove("error") {
                let message = error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("it gave no reason")
                    .to_owned();
                return Err(Error::Refused {
                    plugin: self.plugin.clone(),
                    doing: doing.to_owned(),
                    message,
                });
            }
            let result = answer.remove("result").unwrap_or(Value::Null);
            return serde_json::from_value(result).map_err(|error| bad(error.to_string()));
        }
    }

    fn next_line(
        &mut self,
        deadline: Option<Instant>,
        doing: &str,
        stopped: &dyn Fn() -> bool,
    ) -> Result<String, Error> {
        loop {
            let wait = deadline.map_or(POLL, |deadline| {
                deadline.saturating_duration_since(Instant::now()).min(POLL)
            });
            match self.lines.recv_timeout(wait) {
                Ok(line) => return Ok(line),
                Err(RecvTimeoutError::Timeout) => {
                    if stopped() {
                        return Err(self.stopped(doing));
                    }
                    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                        return Err(Error::TimedOut {
                            plugin: self.plugin.clone(),
                            doing: doing.to_owned(),
                            seconds: self.timeout.as_secs(),
                            output: self.end(),
                        });
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Err(self.stopped(doing)),
            }
        }
    }

    pub(crate) fn shutdown(mut self) {
        let _ = self.request::<Value>("shutdown", Value::Null, "shutting down");
        self.send(&json!({ "jsonrpc": "2.0", "method": "exit" }));
        self.stdin = None;
        let deadline = Instant::now() + GOODBYE;
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.stdin = None;
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            kill(&mut self.child);
        }
    }
}

fn writer(mut stdin: ChildStdin) -> Sender<String> {
    let (sender, lines) = mpsc::channel::<String>();
    thread::spawn(move || {
        for line in lines {
            if stdin
                .write_all(line.as_bytes())
                .and_then(|()| stdin.flush())
                .is_err()
            {
                break;
            }
        }
    });
    sender
}

fn kill(child: &mut Child) {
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
}

fn keep(stderr: impl Read, kept: &Mutex<Vec<String>>) {
    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
        let mut lines = kept.lock().unwrap_or_else(PoisonError::into_inner);
        if lines.len() == KEPT_LINES {
            lines.remove(0);
        }
        lines.push(line);
    }
}
