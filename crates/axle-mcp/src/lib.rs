mod program;
mod run;
mod tools;

use std::io::{self, BufRead, Write};

use serde::Deserialize;
use serde_json::{Map, Value, json};

pub use program::Program;

pub const PROTOCOL_VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

const INSTRUCTIONS: &str = "Axle runs the tasks of this repository, such as build, test and lint, in every package that has them, dependencies first, and keeps their results in a cache. Ask it which projects there are, what a project's settings are, which tasks a run would include, what a change affects and why a task wasn't cached, and use run_tasks to build or test instead of running each package's scripts yourself.";

#[derive(Debug)]
pub struct Finished {
    pub success: bool,
    pub stderr: String,
}

pub trait Axle {
    fn run(&mut self, arguments: &[String], line: &mut dyn FnMut(&str)) -> io::Result<Finished>;
}

#[derive(Deserialize)]
struct Request {
    jsonrpc: String,
    #[serde(default)]
    id: Option<Value>,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    params: Value,
}

#[derive(Deserialize)]
struct Call {
    name: String,
    #[serde(default)]
    arguments: Option<Map<String, Value>>,
}

pub fn serve(input: impl BufRead, mut output: impl Write, axle: &mut impl Axle) -> io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = answer(&line, axle) {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn answer(line: &str, axle: &mut impl Axle) -> Option<Value> {
    let message: Value = match serde_json::from_str(line) {
        Ok(message) => message,
        Err(error) => return Some(failure(&Value::Null, PARSE_ERROR, &error.to_string())),
    };
    let answered = message.get("result").is_some() || message.get("error").is_some();
    let null_id = message.get("id").is_some_and(Value::is_null);
    let request = match message {
        Value::Object(_) => serde_json::from_value::<Request>(message).ok(),
        _ => None,
    }
    .filter(|request| {
        request.jsonrpc == "2.0"
            && !null_id
            && request
                .id
                .as_ref()
                .is_none_or(|id| id.is_string() || id.is_number())
    });
    let Some(request) = request else {
        return Some(failure(
            &Value::Null,
            INVALID_REQUEST,
            "Axle expects one JSON-RPC 2.0 request object per line",
        ));
    };
    let Some(method) = request.method else {
        return request
            .id
            .filter(|_| !answered)
            .map(|id| failure(&id, INVALID_REQUEST, "A JSON-RPC request needs a method"));
    };
    let id = request.id?;
    let result = match method.as_str() {
        "initialize" => Ok(initialized(&request.params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::list() })),
        "tools/call" => match serde_json::from_value::<Call>(request.params) {
            Ok(call) => tools::call(&call.name, call.arguments.unwrap_or_default(), axle)
                .ok_or_else(|| {
                    (
                        INVALID_PARAMS,
                        format!("Axle has no tool named {}", call.name),
                    )
                }),
            Err(error) => Err((INVALID_PARAMS, error.to_string())),
        },
        _ => Err((METHOD_NOT_FOUND, format!("Axle has no method {method}"))),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => failure(&id, code, &message),
    })
}

fn initialized(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = PROTOCOL_VERSIONS
        .into_iter()
        .find(|version| Some(*version) == asked)
        .unwrap_or(PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "axle", "title": "Axle", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}
