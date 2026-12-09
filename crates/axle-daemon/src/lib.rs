use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use axle_engine::Failed;
use axle_filewatch::Changes;
use serde::Deserialize;
use serde_json::{Value, json};

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const INVALID_PARAMS: i64 = -32602;
const METHOD_NOT_FOUND: i64 = -32601;
const FAILED: i64 = -32000;

pub trait Answers {
    fn list(&mut self) -> Result<Value, Failed>;

    fn rehearse(&mut self, tasks: &[String]) -> Result<Value, Failed>;

    fn changed(&mut self, files: &[String]);
}

#[derive(Deserialize)]
struct Message {
    #[serde(default)]
    id: Option<Value>,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    params: Value,
}

#[derive(Deserialize)]
struct Rehearse {
    tasks: Vec<String>,
}

type Output = Arc<Mutex<dyn Write + Send>>;

fn send(output: &Output, message: &Value) -> io::Result<()> {
    let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
    writeln!(output, "{message}")?;
    output.flush()
}

fn failure(code: i64, message: &str, data: Option<Value>) -> Value {
    let mut error = json!({ "code": code, "message": message });
    if let Some(data) = data {
        error["data"] = data;
    }
    error
}

fn failed(failed: &Failed) -> Value {
    failure(
        FAILED,
        &failed.message,
        Some(json!({ "code": failed.code, "hint": failed.hint })),
    )
}

pub fn serve(
    root: &Path,
    ignore: &[String],
    input: impl BufRead,
    output: impl Write + Send + 'static,
    answers: &mut impl Answers,
) -> Result<(), Failed> {
    let (watcher, changes) = axle_filewatch::watch(root, ignore)
        .map_err(|error| Failed::new(error.code(), &error, error.hint()))?;
    let output: Output = Arc::new(Mutex::new(output));
    let unread: Unread = Arc::default();
    forward(changes, Arc::clone(&output), Arc::clone(&unread));
    for line in input.lines() {
        let Ok(line) = line else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        let files = unread.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(files) = files {
            answers.changed(&files);
        }
        let message: Message = match serde_json::from_str(&line) {
            Ok(message) => message,
            Err(error) => {
                let reply = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": failure(PARSE_ERROR, &error.to_string(), None),
                });
                if send(&output, &reply).is_err() {
                    break;
                }
                continue;
            }
        };
        if message.method.as_deref() == Some("exit") {
            break;
        }
        let Some(id) = message.id else {
            continue;
        };
        let reply = match answer(answers, message.method.as_deref(), message.params) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
        };
        if send(&output, &reply).is_err() {
            break;
        }
    }
    drop(watcher);
    Ok(())
}

type Unread = Arc<Mutex<Option<Vec<String>>>>;

fn forward(changes: Receiver<Changes>, output: Output, unread: Unread) {
    thread::spawn(move || {
        for batch in changes {
            unread
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get_or_insert_default()
                .extend(batch.files.iter().cloned());
            let message = json!({
                "jsonrpc": "2.0",
                "method": "changed",
                "params": { "files": batch.files },
            });
            if send(&output, &message).is_err() {
                return;
            }
        }
    });
}

fn answer(answers: &mut impl Answers, method: Option<&str>, params: Value) -> Result<Value, Value> {
    match method.unwrap_or_default() {
        "list" => answers.list().map_err(|error| failed(&error)),
        "rehearse" => match serde_json::from_value::<Rehearse>(params) {
            Ok(params) => answers
                .rehearse(&params.tasks)
                .map_err(|error| failed(&error)),
            Err(error) => Err(failure(INVALID_PARAMS, &error.to_string(), None)),
        },
        "shutdown" => Ok(Value::Null),
        "" => Err(failure(INVALID_REQUEST, "the message has no method", None)),
        method => Err(failure(
            METHOD_NOT_FOUND,
            &format!("axle daemon has no method {method}"),
            None,
        )),
    }
}
