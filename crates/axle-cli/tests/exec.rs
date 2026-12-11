use std::path::{Path, PathBuf};
use std::process::Output;

use axle_test_utils::{axle_command, events, named, stderr, stdout};
use serde_json::Value;

const FOLDER: &str = "console.log(require('path').basename(process.cwd()))";
const FAIL_IN_UI: &str = "process.exit(require('path').basename(process.cwd()) === 'ui' ? 3 : 0)";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/pnpm")
}

fn exec(args: &[&str]) -> Output {
    axle_command(env!("CARGO_BIN_EXE_axle"), &fixture(), &["exec"])
        .args(args)
        .output()
        .expect("the axle binary runs")
}

fn position(events: &[Value], name: &str, task: &str) -> usize {
    events
        .iter()
        .position(|event| event["event"] == name && event["task"] == task)
        .unwrap_or_else(|| panic!("no {name} for {task}"))
}

#[test]
fn runs_the_command_in_each_package_folder_dependencies_first() {
    let output = exec(&["--json", "--", "node", "-e", FOLDER]);
    assert!(output.status.success(), "{}", stderr(&output));
    let events = events(&stdout(&output));
    let lines: Vec<(&str, &str)> = named(&events, "output")
        .iter()
        .map(|event| {
            (
                event["task"].as_str().unwrap_or_default(),
                event["line"].as_str().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        lines,
        [("@fixture/ui#exec", "ui"), ("@fixture/web#exec", "web")]
    );
    assert!(
        position(&events, "task-finished", "@fixture/ui#exec")
            < position(&events, "task-started", "@fixture/web#exec")
    );
}

#[test]
fn runs_only_in_the_chosen_packages() {
    let output = exec(&["--json", "--filter", "@fixture/web", "node", "-e", FOLDER]);
    assert!(output.status.success(), "{}", stderr(&output));
    let events = events(&stdout(&output));
    let started: Vec<&Value> = named(&events, "task-started")
        .iter()
        .map(|event| &event["task"])
        .collect();
    assert_eq!(started, ["@fixture/web#exec"]);
}

#[test]
fn stops_at_a_failure_unless_told_to_continue() {
    let output = exec(&["--json", "--", "node", "-e", FAIL_IN_UI]);
    assert_eq!(output.status.code(), Some(3));
    let stopped = events(&stdout(&output));
    assert_eq!(named(&stopped, "task-started").len(), 1, "{stopped:?}");

    let output = exec(&["--json", "--continue", "--", "node", "-e", FAIL_IN_UI]);
    assert_eq!(output.status.code(), Some(3));
    let events = events(&stdout(&output));
    let finished: Vec<(&Value, &Value)> = named(&events, "task-finished")
        .iter()
        .map(|event| (&event["task"], &event["status"]))
        .collect();
    assert_eq!(
        finished,
        [
            (&Value::from("@fixture/ui#exec"), &Value::from("failed")),
            (&Value::from("@fixture/web#exec"), &Value::from("passed")),
        ]
    );
}

#[test]
fn labels_each_line_with_its_package_and_names_the_command() {
    let output = exec(&["--ui", "stream", "--", "node", "-e", FOLDER]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("Running node -e"), "{text}");
    assert!(!text.contains(" with npm"), "{text}");
    assert!(
        text.lines()
            .any(|line| line.starts_with("@fixture/web#exec") && line.trim_end().ends_with("web")),
        "{text}"
    );
}

#[test]
fn needs_a_command() {
    let output = exec(&[]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("no command was given"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn passes_each_argument_as_it_is_and_the_whole_environment() {
    let tricky = [
        "a\"&echo INJECTED&\"b",
        "%PATH%",
        "ends\\",
        "c\\\"d",
        "",
        "p q",
        "!x!",
        "(y);z",
    ];
    let mut args = vec![
        "--json",
        "--filter",
        "@fixture/ui",
        "--",
        "node",
        "-e",
        "console.log(JSON.stringify([process.env.AXLE_EXEC_TEST, ...process.argv.slice(1)]))",
    ];
    args.extend(tricky);
    let output = axle_command(env!("CARGO_BIN_EXE_axle"), &fixture(), &["exec"])
        .args(&args)
        .env("AXLE_EXEC_TEST", "seen")
        .output()
        .expect("the axle binary runs");
    assert!(output.status.success(), "{}", stderr(&output));
    let events = events(&stdout(&output));
    let printed: Vec<&str> = named(&events, "output")
        .iter()
        .filter_map(|event| event["line"].as_str())
        .collect();
    let mut expected = vec!["seen"];
    expected.extend(tricky);
    assert_eq!(
        printed
            .first()
            .and_then(|line| serde_json::from_str::<Vec<String>>(line).ok()),
        Some(expected.iter().map(|text| (*text).to_owned()).collect()),
        "{printed:?}"
    );
}
