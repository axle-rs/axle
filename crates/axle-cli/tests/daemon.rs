use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use axle_test_utils::{axle_command, git_repo, plugin, stderr, stdout};
use serde_json::{Value, json};

const PATIENCE: Duration = Duration::from_secs(60);

fn ask(
    input: &mut ChildStdin,
    output: &Receiver<Value>,
    id: u32,
    method: &str,
    params: &Value,
) -> Value {
    let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    writeln!(input, "{message}").expect("the daemon reads");
    let reply = output.recv_timeout(PATIENCE).expect("the daemon answers");
    assert_eq!(reply["id"], id, "{reply}");
    reply["result"].clone()
}

fn printed(folder: &Path, args: &[&str]) -> Value {
    let output = axle_command(env!("CARGO_BIN_EXE_axle"), folder, args)
        .output()
        .expect("axle runs");
    serde_json::from_str(&stdout(&output)).expect("axle prints JSON")
}

fn started(folder: &Path) -> (Child, ChildStdin, Receiver<Value>) {
    let mut child = axle_command(env!("CARGO_BIN_EXE_axle"), folder, &["daemon"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("axle daemon starts");
    let input = child.stdin.take().expect("its input is piped");
    let lines = BufReader::new(child.stdout.take().expect("its output is piped"));
    let (sender, output) = mpsc::channel();
    thread::spawn(move || {
        for line in lines.lines().map_while(Result::ok) {
            let message: Value = serde_json::from_str(&line).expect("each line is JSON");
            if sender.send(message).is_err() {
                return;
            }
        }
    });
    (child, input, output)
}

fn stop(child: Child, mut input: ChildStdin) -> String {
    writeln!(input, r#"{{"jsonrpc":"2.0","method":"exit"}}"#).expect("the daemon reads");
    let stopped = child.wait_with_output().expect("the daemon stops");
    assert!(stopped.status.success());
    stderr(&stopped)
}

#[test]
fn answers_without_a_broken_plugin_and_stays_up() {
    let source = plugin("crashes").display().to_string().replace('\\', "/");
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (
            "packages/core/package.json",
            r#"{ "name": "core", "scripts": { "build": "node -e \"\"" } }"#,
        ),
        (
            "axle.toml",
            &format!("[plugins.crashes]\nsource = \"{source}\"\n"),
        ),
    ]);
    let (child, mut input, output) = started(dir.path());
    let listed = ask(&mut input, &output, 1, "list", &json!({}));
    assert_eq!(listed, printed(dir.path(), &["list", "--json"]));
    assert_eq!(listed["packages"][0]["name"], "core");
    let again = ask(&mut input, &output, 2, "list", &json!({}));
    assert_eq!(again, listed);
    let warned = stop(child, input);
    assert!(
        warned.contains("Axle carried on without the plugin crashes"),
        "{warned}"
    );
}

#[test]
fn answers_as_the_commands_do_and_tells_of_changes() {
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (
            "packages/core/package.json",
            r#"{ "name": "core", "scripts": { "build": "node -e \"\"" } }"#,
        ),
        ("packages/core/index.js", "core"),
    ]);
    let (child, mut input, output) = started(dir.path());

    assert_eq!(
        ask(&mut input, &output, 1, "list", &json!({})),
        printed(dir.path(), &["list", "--json"])
    );
    assert_eq!(
        ask(
            &mut input,
            &output,
            2,
            "rehearse",
            &json!({ "tasks": ["build"] })
        ),
        printed(dir.path(), &["run", "build", "--dry=json"])
    );

    fs::write(dir.path().join("packages/core/index.js"), "changed").expect("an edit");
    let changed = output
        .recv_timeout(PATIENCE)
        .expect("the daemon tells of the change");
    assert_eq!(changed["method"], "changed");
    assert_eq!(
        changed["params"]["files"],
        json!(["packages/core/index.js"])
    );

    stop(child, input);
}
