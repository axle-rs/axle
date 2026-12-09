use std::collections::VecDeque;
use std::io;

use axle_mcp::{Axle, Finished, PROTOCOL_VERSIONS, serve};
use serde_json::{Value, json};

#[derive(Default)]
struct Fake {
    calls: Vec<Vec<String>>,
    replies: VecDeque<(bool, String, String)>,
}

impl Fake {
    fn replying(replies: &[(bool, &str, &str)]) -> Self {
        Self {
            calls: Vec::new(),
            replies: replies
                .iter()
                .map(|(success, stdout, stderr)| {
                    (*success, (*stdout).to_owned(), (*stderr).to_owned())
                })
                .collect(),
        }
    }
}

impl Axle for Fake {
    fn run(&mut self, arguments: &[String], line: &mut dyn FnMut(&str)) -> io::Result<Finished> {
        self.calls.push(arguments.to_vec());
        let (success, stdout, stderr) = self
            .replies
            .pop_front()
            .ok_or_else(|| io::Error::other("no reply left"))?;
        stdout.lines().for_each(line);
        Ok(Finished { success, stderr })
    }
}

fn lines(messages: &[Value]) -> String {
    messages
        .iter()
        .map(|message| format!("{message}\n"))
        .collect::<Vec<_>>()
        .concat()
}

fn session(messages: &[Value], fake: &mut Fake) -> Vec<Value> {
    let input = lines(messages);
    let mut output = Vec::new();
    serve(input.as_bytes(), &mut output, fake).expect("the session ends cleanly");
    String::from_utf8(output)
        .expect("the replies are UTF-8")
        .lines()
        .map(|line| serde_json::from_str(line).expect("each reply is one line of JSON"))
        .collect()
}

fn call(id: u64, name: &str, arguments: &Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": { "name": name, "arguments": arguments },
    })
}

fn answer(name: &str, arguments: &Value, fake: &mut Fake) -> Value {
    let replies = session(&[call(1, name, arguments)], fake);
    assert_eq!(replies.len(), 1, "{replies:?}");
    replies[0]["result"].clone()
}

#[test]
fn initializes_with_a_version_both_sides_support() {
    let initialize = |version: &str| {
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": version, "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } },
        })
    };
    let replies = session(
        &[
            initialize("2025-06-18"),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            initialize("2024-11-05"),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
            initialize("2025-03-26"),
        ],
        &mut Fake::default(),
    );
    assert_eq!(
        replies.len(),
        4,
        "a notification gets no reply: {replies:?}"
    );
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "axle");
    assert_eq!(
        replies[0]["result"]["capabilities"]["tools"],
        json!({ "listChanged": false })
    );
    assert_eq!(
        replies[1]["result"]["protocolVersion"],
        PROTOCOL_VERSIONS[0]
    );
    assert_eq!(
        replies[2],
        json!({ "jsonrpc": "2.0", "id": 2, "result": {} })
    );
    assert_eq!(replies[3]["result"]["protocolVersion"], "2025-03-26");
}

#[test]
fn lists_six_tools_and_only_run_tasks_changes_anything() {
    let replies = session(
        &[json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })],
        &mut Fake::default(),
    );
    let tools = replies[0]["result"]["tools"]
        .as_array()
        .expect("a list of tools");
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(
        names,
        [
            "list_projects",
            "show_project",
            "list_tasks",
            "affected",
            "explain_miss",
            "run_tasks"
        ]
    );
    for tool in tools {
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        assert_eq!(tool["inputSchema"]["additionalProperties"], false, "{tool}");
        assert_eq!(
            tool["annotations"]["readOnlyHint"],
            tool["name"] != "run_tasks",
            "{tool}"
        );
    }
}

#[test]
fn answers_each_question_by_running_axle_with_json() {
    let mut fake = Fake::replying(&[
        (
            true,
            "{\n  \"formatVersion\": 1,\n  \"packages\": []\n}",
            "warning: a filter matches nothing",
        ),
        (true, "{ \"name\": \"web\" }", ""),
        (true, "{ \"tasks\": [] }", ""),
        (true, "{ \"affected\": [] }", ""),
        (true, "web#build would run: a file changed.", ""),
    ]);
    let listed = answer(
        "list_projects",
        &json!({ "filter": ["./apps/*", "-web"], "affected": true }),
        &mut fake,
    );
    assert_eq!(listed["isError"], false);
    assert_eq!(
        listed["structuredContent"],
        json!({ "formatVersion": 1, "packages": [] })
    );
    assert_eq!(
        listed["content"][1]["text"],
        "warning: a filter matches nothing"
    );
    answer("show_project", &json!({ "name": "web" }), &mut fake);
    answer(
        "list_tasks",
        &json!({ "tasks": ["build", "web#test"] }),
        &mut fake,
    );
    answer(
        "affected",
        &json!({ "base": "main", "head": "HEAD" }),
        &mut fake,
    );
    let explained = answer("explain_miss", &json!({ "task": "web#build" }), &mut fake);
    assert_eq!(
        explained["content"][0]["text"],
        "web#build would run: a file changed."
    );
    assert!(explained.get("structuredContent").is_none());
    assert_eq!(
        fake.calls,
        [
            vec![
                "list",
                "--json",
                "--filter=./apps/*",
                "--filter=-web",
                "--affected"
            ],
            vec!["show", "web", "--json"],
            vec!["graph", "build", "web#test", "--format=json"],
            vec!["affected", "--json", "--base=main", "--head=HEAD"],
            vec!["why", "miss", "web#build"],
        ]
    );
}

#[test]
fn reports_wrong_arguments_and_axle_errors_as_tool_errors() {
    let mut fake = Fake::replying(&[(false, "", "error: there is no package named nope")]);
    for (name, arguments) in [
        ("show_project", json!({})),
        ("show_project", json!({ "name": "--force" })),
        ("list_projects", json!({ "unknown": true })),
        ("list_tasks", json!({ "tasks": [] })),
        ("run_tasks", json!({ "tasks": ["build", "--force"] })),
        ("explain_miss", json!({ "task": 3 })),
    ] {
        let refused = answer(name, &arguments, &mut fake);
        assert_eq!(refused["isError"], true, "{name} {arguments}: {refused}");
    }
    assert!(fake.calls.is_empty(), "{:?}", fake.calls);
    let failed = answer("show_project", &json!({ "name": "nope" }), &mut fake);
    assert_eq!(failed["isError"], true);
    assert_eq!(
        failed["content"][0]["text"],
        "error: there is no package named nope"
    );
}

#[test]
fn answers_protocol_mistakes_with_json_rpc_errors() {
    let input = concat!(
        "not json\n",
        "[1, 2]\n",
        "[\"x\", \"tools/list\", {}]\n",
        "[{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"ping\"}]\n",
        "{\"id\":6,\"method\":\"ping\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":{\"a\":1},\"method\":\"ping\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"ping\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"resources/list\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"nope\"}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":4,\"result\":{}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":5}\n",
    );
    let mut output = Vec::new();
    serve(input.as_bytes(), &mut output, &mut Fake::default()).expect("the session ends cleanly");
    let codes: Vec<(Value, Value)> = String::from_utf8(output)
        .expect("the replies are UTF-8")
        .lines()
        .map(|line| {
            let reply: Value = serde_json::from_str(line).expect("each reply is JSON");
            (reply["id"].clone(), reply["error"]["code"].clone())
        })
        .collect();
    assert_eq!(
        codes,
        [
            (Value::Null, json!(-32700)),
            (Value::Null, json!(-32600)),
            (Value::Null, json!(-32600)),
            (Value::Null, json!(-32600)),
            (Value::Null, json!(-32600)),
            (Value::Null, json!(-32600)),
            (Value::Null, json!(-32600)),
            (json!(1), json!(-32601)),
            (json!(2), json!(-32602)),
            (json!(3), json!(-32602)),
            (json!(5), json!(-32600)),
        ]
    );
}

#[test]
fn runs_tasks_and_keeps_the_end_of_each_failed_tasks_output() {
    let planned = "{\"run\":1,\"event\":\"warning\",\"code\":\"filter-matches-nothing\",\"message\":\"m\",\"hint\":\"\"}\n{\n  \"tasks\": [{ \"task\": \"web#build\", \"persistent\": false }]\n}";
    let mut events = vec![
        json!({ "run": 1, "event": "run-started", "protocol": 1, "tasks": 2, "concurrency": 2 }),
        json!({ "run": 1, "event": "output", "task": "ui#build", "stream": "stdout", "line": "fine" }),
        json!({ "run": 1, "event": "task-finished", "task": "ui#build", "status": "passed", "exitCode": 0, "durationMs": 5 }),
    ];
    events.extend((1..=250).map(|number| {
        json!({ "run": 1, "event": "output", "task": "web#build", "stream": "stderr", "line": format!("line {number}") })
    }));
    events.push(json!({ "run": 1, "event": "task-finished", "task": "web#build", "status": "failed", "exitCode": 2, "durationMs": 9 }));
    events.push(json!({ "run": 1, "event": "task-skipped", "task": "app#build", "reason": "dependency-failed" }));
    events.push(json!({ "run": 1, "event": "run-finished", "passed": 1, "cached": 0, "failed": 1, "skipped": 1, "durationMs": 20 }));
    let ran = lines(&events);
    let mut fake = Fake::replying(&[(true, planned, ""), (false, &ran, "")]);
    let result = answer(
        "run_tasks",
        &json!({ "tasks": ["build"], "filter": ["web..."] }),
        &mut fake,
    );
    assert_eq!(
        fake.calls,
        [
            vec!["run", "build", "--filter=web...", "--dry=json"],
            vec!["run", "build", "--filter=web...", "--json", "--ui=stream"],
        ]
    );
    assert_eq!(result["isError"], true);
    let report = &result["structuredContent"];
    assert_eq!(report["failed"], 1);
    assert_eq!(
        report["tasks"][2],
        json!({ "task": "app#build", "status": "skipped", "reason": "dependency-failed" })
    );
    assert_eq!(
        report["tasks"][0],
        json!({ "task": "ui#build", "status": "passed", "exitCode": 0, "durationMs": 5 })
    );
    let output = report["tasks"][1]["output"]
        .as_array()
        .expect("the failed task's output");
    assert_eq!(output.len(), 200);
    assert_eq!(output[0], "line 51");
    assert_eq!(output[199], "line 250");
    let text = result["content"][0]["text"].as_str().expect("a summary");
    assert!(
        text.starts_with("1 passed, 0 of them from the cache; 1 failed; 1 skipped."),
        "{text}"
    );
    assert!(
        text.contains("web#build failed with exit code 2:\nline 51\n"),
        "{text}"
    );
}

#[test]
fn refuses_persistent_tasks_and_reports_errors_before_the_run() {
    let mut fake = Fake::replying(&[(
        true,
        "{ \"tasks\": [{ \"task\": \"web#dev\", \"persistent\": true }, { \"task\": \"ui#build\", \"persistent\": false }] }",
        "",
    )]);
    let refused = answer("run_tasks", &json!({ "tasks": ["dev"] }), &mut fake);
    assert_eq!(refused["isError"], true);
    let text = refused["content"][0]["text"].as_str().expect("a reason");
    assert!(
        text.contains("persistent tasks") && text.contains("web#dev") && !text.contains("ui#build"),
        "{text}"
    );
    assert_eq!(fake.calls.len(), 1, "nothing ran: {:?}", fake.calls);

    let mut fake = Fake::replying(&[(
        false,
        "{\"run\":1,\"event\":\"error\",\"code\":\"unknown-task\",\"message\":\"no package has a script named nope\",\"hint\":\"Run axle list to see every package and its scripts.\"}",
        "",
    )]);
    let refused = answer("run_tasks", &json!({ "tasks": ["nope"] }), &mut fake);
    assert_eq!(
        refused["content"][0]["text"],
        "no package has a script named nope\nRun axle list to see every package and its scripts."
    );
}
