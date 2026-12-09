use std::io::Write;
use std::path::Path;
use std::process::Stdio;

use axle_test_utils::{axle_command, git_repo, stderr, write};
use serde_json::{Value, json};

const ROOT: &str = r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#;
const CORE: &str =
    r#"{ "name": "core", "scripts": { "build": "node -e \"console.log('core built')\"" } }"#;
const DESCRIPTION: &str = "Builds the core";
const CORE_SETTINGS: &str = "[tasks.build]\ndescription = \"Builds the core\"\n";
const WEB: &str = r#"{ "name": "web", "dependencies": { "core": "*" }, "scripts": { "build": "node -e \"console.log('web broke'); process.exit(3)\"" } }"#;

fn call(id: u64, name: &str, arguments: &Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": { "name": name, "arguments": arguments },
    })
}

fn session(dir: &Path, messages: &[Value]) -> Vec<Value> {
    let mut child = axle_command(env!("CARGO_BIN_EXE_axle"), dir, &["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the axle binary starts");
    let mut input = child.stdin.take().expect("a pipe to the server");
    for message in messages {
        writeln!(input, "{message}").expect("the server reads its input");
    }
    drop(input);
    let output = child.wait_with_output().expect("the server ends");
    assert!(output.status.success(), "{}", stderr(&output));
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line of standard output is JSON-RPC"))
        .collect()
}

#[test]
fn an_agent_can_find_projects_tasks_and_changes_and_run_tasks() {
    let dir = git_repo(&[
        ("package.json", ROOT),
        ("packages/core/package.json", CORE),
        ("packages/core/axle.toml", CORE_SETTINGS),
        ("packages/web/package.json", WEB),
    ]);
    write(dir.path(), &[("packages/core/index.js", "changed")]);
    let messages = [
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } },
        }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        call(3, "list_projects", &json!({ "filter": ["web"] })),
        call(4, "show_project", &json!({ "name": "core" })),
        call(5, "list_tasks", &json!({ "tasks": ["build"] })),
        call(6, "affected", &json!({ "base": "HEAD" })),
        call(7, "explain_miss", &json!({ "task": "core#build" })),
        call(8, "run_tasks", &json!({ "tasks": ["build"] })),
        call(9, "show_project", &json!({ "name": "nope" })),
        call(10, "build", &json!({})),
    ];
    let replies = session(dir.path(), &messages);
    let ids: Vec<u64> = replies
        .iter()
        .filter_map(|reply| reply["id"].as_u64())
        .collect();
    assert_eq!(ids, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    let result = |id: usize| &replies[id - 1]["result"];

    assert_eq!(result(1)["protocolVersion"], "2025-11-25");
    assert_eq!(result(2)["tools"].as_array().map(Vec::len), Some(6));

    let projects = &result(3)["structuredContent"]["packages"];
    assert_eq!(projects.as_array().map(Vec::len), Some(1), "{projects}");
    assert_eq!(projects[0]["name"], "web");

    assert_eq!(result(4)["isError"], false, "{}", result(4));
    let core = &result(4)["structuredContent"];
    assert_eq!(core["name"], "core");
    assert_eq!(core["tasks"]["build"]["description"]["value"], DESCRIPTION);

    let tasks: Vec<(&Value, &Value)> = result(5)["structuredContent"]["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|task| (&task["task"], &task["description"]))
        .collect();
    assert_eq!(
        tasks,
        [
            (&json!("core#build"), &json!(DESCRIPTION)),
            (&json!("web#build"), &Value::Null)
        ]
    );

    let affected = result(6)["structuredContent"].to_string();
    assert!(
        affected.contains("\"core\"") && affected.contains("\"web\""),
        "{affected}"
    );

    assert_eq!(result(7)["isError"], false, "{}", result(7));
    assert!(
        result(7)["content"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("core#build")),
        "{}",
        result(7)
    );

    let ran = result(8);
    assert_eq!(ran["isError"], true, "{ran}");
    assert_eq!(ran["structuredContent"]["failed"], 1, "{ran}");
    let web = ran["structuredContent"]["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|task| task["task"] == "web#build")
        .expect("web#build ran");
    assert_eq!(web["status"], "failed");
    assert_eq!(web["exitCode"], 3);
    assert!(web["output"].to_string().contains("web broke"), "{web}");

    assert_eq!(result(9)["isError"], true);
    assert!(
        result(9)["content"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("nope")),
        "{}",
        result(9)
    );
    assert_eq!(replies[9]["error"]["code"], -32602);
}
