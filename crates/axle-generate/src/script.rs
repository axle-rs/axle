use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::{Contents, Project, Repository};

pub const LIMIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(20);
const JSON: &str = "json";
const MISSING: &str = "missing";
const UPDATE: &str = "update";
const RUNNER: &str = r"import { pathToFileURL } from 'node:url'
const chunks = []
for await (const chunk of process.stdin) chunks.push(chunk)
const { file, variables, projects, repository } = JSON.parse(Buffer.concat(chunks).toString('utf8'))
const generator = await import(pathToFileURL(file).href)
if (typeof generator.default !== 'function') {
    throw new Error(`${file} must export a function as its default export`)
}
const files = await generator.default({ variables, projects, ...repository })
process.stdout.write('\n' + JSON.stringify(files ?? null) + '\n')
";

pub(crate) struct Failure {
    pub reason: String,
    pub output: String,
}

pub(crate) fn run(
    folder: &Path,
    script: &Path,
    values: &BTreeMap<String, String>,
    projects: &[Project],
    repository: &Repository,
) -> Result<Vec<(String, Contents)>, Failure> {
    let failure = |reason: String, output: String| Failure { reason, output };
    let mut command = Command::new("node");
    command
        .args(["--input-type=module", "--eval", RUNNER])
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .spawn()
        .map_err(|error| failure(format!("couldn't start node: {error}"), String::new()))?;
    let input = json!({ "file": script, "variables": values, "projects": projects, "repository": repository }).to_string();
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let stdout = collected(child.stdout.take());
    let stderr = collected(child.stderr.take());
    let succeeded = finished(&mut child).map_err(|reason| failure(reason, String::new()))?;
    let output = joined(stdout);
    let errors = joined(stderr);
    if !succeeded {
        return Err(failure(
            "its script stopped with an error".to_owned(),
            errors,
        ));
    }
    let answer = output
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    let Ok(Value::Object(files)) = serde_json::from_str(answer) else {
        return Err(failure(
            "its script must return an object with each file's path and contents".to_owned(),
            errors,
        ));
    };
    files
        .into_iter()
        .map(|(path, value)| {
            contents(value).map(|contents| (path.clone(), contents)).ok_or_else(|| {
                failure(
                    format!(
                        "its script returned something other than text, {{ {JSON}: {{ ... }} }}, {{ {MISSING}: \"...\" }} or {{ {UPDATE}: \"...\" }}, for {path}"
                    ),
                    errors.clone(),
                )
            })
        })
        .collect()
}

fn contents(value: Value) -> Option<Contents> {
    match value {
        Value::String(text) => Some(Contents::Text(text)),
        Value::Object(mut wrapper) if wrapper.len() == 1 => {
            match (
                wrapper.remove(JSON),
                wrapper.remove(MISSING),
                wrapper.remove(UPDATE),
            ) {
                (Some(merged @ Value::Object(_)), None, None) => Some(Contents::Json(merged)),
                (None, Some(Value::String(text)), None) => Some(Contents::Missing(text)),
                (None, None, Some(Value::String(text))) => Some(Contents::Update(text)),
                _ => None,
            }
        }
        _ => None,
    }
}

fn finished(child: &mut Child) -> Result<bool, String> {
    let deadline = Instant::now() + LIMIT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
            Ok(None) => {
                kill(child);
                return Err(format!(
                    "its script took longer than {} seconds",
                    LIMIT.as_secs()
                ));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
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

fn collected(pipe: Option<impl Read + Send + 'static>) -> Option<JoinHandle<String>> {
    pipe.map(|mut pipe| {
        thread::spawn(move || {
            let mut text = Vec::new();
            let _ = pipe.read_to_end(&mut text);
            String::from_utf8_lossy(&text).into_owned()
        })
    })
}

fn joined(reader: Option<JoinHandle<String>>) -> String {
    reader
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default()
        .trim()
        .to_owned()
}
