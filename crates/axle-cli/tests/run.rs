use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use axle_test_utils::{axle, axle_command, events, git_repo, repo, stderr, stdout};
use serde_json::{Value, json};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn command(folder: &Path, args: &[&str]) -> Command {
    axle_command(env!("CARGO_BIN_EXE_axle"), folder, args)
}

#[test]
fn runs_a_script_in_every_package_dependencies_first() {
    let output = axle!(&fixture("tasks"), &["run", "build", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let finished: Vec<String> = events(&stdout(&output))
        .iter()
        .filter(|event| event["event"] == "task-finished")
        .map(|event| event["task"].as_str().expect("a name").to_owned())
        .collect();
    assert_eq!(finished.len(), 4);
    assert_eq!(finished[0], "@fixture/core#build");
    assert_eq!(finished[3], "@fixture/web#build");
    let last = events(&stdout(&output)).pop().expect("a last event");
    assert_eq!(
        (&last["event"], &last["passed"], &last["failed"]),
        (&json!("run-finished"), &json!(4), &json!(0))
    );
    let all = events(&stdout(&output));
    assert_eq!(
        (&all[0]["event"], &all[0]["protocol"]),
        (&json!("run-started"), &json!(1))
    );
    assert!(all.iter().all(|event| event["run"] == 1), "{all:?}");
}

#[test]
fn labels_each_line_and_ends_with_a_summary() {
    let output = axle!(&fixture("tasks"), &["run", "//#lint", "--concurrency", "1"]);
    let text = stdout(&output);
    assert!(
        text.starts_with("Running lint in the root with npm.\n"),
        "{text}"
    );
    assert!(text.contains("\n//#lint  linted\n"), "{text}");
    assert!(text.contains("\n1 task passed in "), "{text}");
}

#[test]
fn exits_with_the_failing_scripts_code_and_explains_it() {
    let output = axle!(&fixture("tasks"), &["run", "broken", "--env-mode", "loose"]);
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(
        stderr(&output),
        "error: @fixture/core#broken failed with exit code 3\n\
         hint: Run axle run @fixture/core#broken --only to see it by itself.\n"
    );
    assert!(!stdout(&output).contains("unreached"));
    assert!(stdout(&output).contains("0 tasks passed, 1 failed, 1 didn't run to the end in "));
}

#[test]
fn names_the_variables_strict_mode_left_out_only_when_the_output_mentions_them() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "scripts": { "deploy": "node deploy.js", "check": "node check.js" } }"#,
        ),
        (
            "deploy.js",
            "if (!process.env.AXLE_TEST_TOKEN) { console.error('AXLE_TEST_TOKEN is missing'); process.exit(1) }\n",
        ),
        ("check.js", "console.error('2 is not 3'); process.exit(1)\n"),
    ]);
    let named = command(dir.path(), &["run", "//#deploy"])
        .env("AXLE_TEST_TOKEN", "secret")
        .output()
        .expect("the axle binary runs");
    assert!(
        stderr(&named).contains(
            "Its output names AXLE_TEST_TOKEN, which strict mode left out; if it needs it, list it under env in axle.toml."
        ),
        "{}",
        stderr(&named)
    );
    let unrelated = command(dir.path(), &["run", "//#check"])
        .env("AXLE_TEST_TOKEN", "secret")
        .output()
        .expect("the axle binary runs");
    assert!(
        !stderr(&unrelated).contains("strict mode"),
        "{}",
        stderr(&unrelated)
    );
}

#[test]
fn keeps_going_when_asked() {
    let output = axle!(&fixture("tasks"), &["run", "broken", "--continue"]);
    assert_eq!(output.status.code(), Some(3));
    assert!(stdout(&output).contains("unreached"));
}

#[test]
fn passes_arguments_to_the_script() {
    let output = axle!(
        &fixture("tasks"),
        &["run", "arguments", "--", "--watch", "a b"],
    );
    let text = stdout(&output);
    assert!(text.contains(r#"["--watch","a b"]"#), "{text}");
}

#[test]
fn prints_only_what_output_logs_asks_for() {
    let none = axle!(
        &fixture("tasks"),
        &["run", "//#lint", "--output-logs", "none"],
    );
    assert!(!stdout(&none).contains("linted"));
    let passed = axle!(
        &fixture("tasks"),
        &["run", "//#lint", "--output-logs", "errors-only"],
    );
    assert!(!stdout(&passed).contains("linted"));
}

#[test]
fn groups_each_tasks_output_in_ci() {
    let output = command(&fixture("tasks"), &["run", "build"])
        .env("CI", "1")
        .output()
        .expect("the axle binary runs");
    let mut labels: Vec<String> = stdout(&output)
        .lines()
        .filter(|line| line.starts_with('@'))
        .filter_map(|line| line.split_whitespace().next().map(ToOwned::to_owned))
        .collect();
    labels.dedup();
    assert_eq!(labels.len(), 4, "{labels:?}");
}

#[test]
fn shows_what_would_run_without_running_it() {
    let folder = fixture("tasks");
    let output = axle!(
        &folder,
        &[
            "run",
            "test",
            "--dry=json",
            "--concurrency",
            "2",
            "--",
            "-u",
        ],
    );
    let mut report: Value = serde_json::from_str(&stdout(&output)).expect("the report is JSON");
    for task in report["tasks"].as_array_mut().expect("a list of tasks") {
        let hash = task
            .as_object_mut()
            .and_then(|task| task.remove("hash"))
            .expect("each task has a hash");
        assert_eq!(hash.as_str().map(str::len), Some(64), "{hash}");
    }
    assert_eq!(
        report,
        json!({
            "formatVersion": 1,
            "packageManager": "npm",
            "concurrency": 2,
            "tasks": [
                {
                    "task": "@fixture/core#test",
                    "package": "@fixture/core",
                    "script": "test",
                    "variant": null,
                    "description": null,
                    "folder": "packages/core",
                    "persistent": false,
                    "command": ["npm", "run", "test", "--", "-u"],
                    "waitsFor": [],
                    "cache": "off",
                    "lastRun": null
                },
                {
                    "task": "@fixture/web#test",
                    "package": "@fixture/web",
                    "script": "test",
                    "variant": null,
                    "description": null,
                    "folder": "packages/web",
                    "persistent": false,
                    "command": ["npm", "run", "test", "--", "-u"],
                    "waitsFor": ["@fixture/core#test"],
                    "cache": "off",
                    "lastRun": null
                }
            ]
        })
    );
    let text = stdout(&axle!(&folder, &["run", "test", "--dry"]));
    assert!(
        text.contains("  Waits for:  @fixture/core#test\n"),
        "{text}"
    );
}

#[test]
fn writes_a_profile() {
    let dir = repo(&[]);
    let file = dir.path().join("profile.json");
    let path = file.to_str().expect("a readable path");
    let output = axle!(&fixture("tasks"), &["run", "//#lint", "--profile", path]);
    assert!(output.status.success(), "{}", stderr(&output));
    let profile: Value = serde_json::from_str(&fs::read_to_string(&file).expect("the profile"))
        .expect("the profile is JSON");
    assert_eq!(profile["traceEvents"][0]["name"], "//#lint");
}

#[test]
fn explains_a_profile_it_cannot_write() {
    let output = axle!(
        &fixture("tasks"),
        &["run", "//#lint", "--profile", "no-such-folder/profile.json"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("couldn't write the profile to"));
    assert_eq!(stdout(&output), "");
}

#[test]
fn writes_the_output_and_summary_to_a_log_file_without_colours() {
    let paint = r#"{ "name": "NAME", "scripts": { "paint": "node ../../paint.js" } }"#;
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        ("axle.toml", "[run]\nlogFile = \"config.log\"\n"),
        (
            "paint.js",
            r#"console.log("\u001b[31m" + require("path").basename(process.cwd()) + "\u001b[0m")"#,
        ),
        ("packages/a/package.json", &paint.replace("NAME", "a")),
        ("packages/b/package.json", &paint.replace("NAME", "b")),
    ]);
    let inside = dir.path().join("packages/a");
    let output = axle!(&inside, &["run", "paint", "--log-file", "flag.log"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let output = axle!(
        &inside,
        &["run", "paint"],
        &[("AXLE_LOG_FILE", "variable.log")]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let output = axle!(&inside, &["exec", "--", "node", "../../paint.js"]);
    assert!(output.status.success(), "{}", stderr(&output));
    for (file, task) in [
        ("packages/a/flag.log", "paint"),
        ("packages/a/variable.log", "paint"),
        ("config.log", "exec"),
    ] {
        let text = fs::read_to_string(dir.path().join(file)).expect("the log");
        for line in [format!("a#{task}  a\n"), format!("b#{task}  b\n")] {
            assert!(text.contains(&line), "{file}: {line}\n{text}");
        }
        assert!(text.contains("\n2 tasks passed in "), "{file}: {text}");
        assert!(!text.contains('\u{1b}'), "{file}: {text}");
    }
}

#[test]
fn warns_when_a_file_it_writes_would_count_as_an_input() {
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "ignored.log\n.gitconfig-for-tests\n"),
        (
            "packages/a/package.json",
            r#"{ "name": "a", "scripts": { "build": "node -e 0" } }"#,
        ),
    ]);
    let warned = "is in the repository and Git doesn't ignore it";
    let output = axle!(dir.path(), &["run", "build", "--log-file", "run.log"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains(&format!("warning: run.log {warned}")),
        "{}",
        stderr(&output)
    );
    let output = axle!(dir.path(), &["run", "build", "--profile", "profile.json"]);
    assert!(
        stderr(&output).contains(&format!("warning: profile.json {warned}")),
        "{}",
        stderr(&output)
    );
    for quiet in ["ignored.log", ".axle/run.log"] {
        let output = axle!(dir.path(), &["run", "build", "--log-file", quiet]);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(!stderr(&output).contains(warned), "{}", stderr(&output));
    }
}

#[test]
fn writes_why_a_task_failed_to_the_log_file() {
    let dir = repo(&[]);
    let file = dir.path().join("run.log");
    let path = file.to_str().expect("a readable path");
    let output = axle!(
        &fixture("tasks"),
        &[
            "run",
            "broken",
            "--env-mode",
            "loose",
            "--log-file",
            path,
            "--json"
        ],
    );
    assert_eq!(output.status.code(), Some(3));
    let text = fs::read_to_string(&file).expect("the log");
    assert!(
        text.contains(
            "error: @fixture/core#broken failed with exit code 3\nhint: Run axle run @fixture/core#broken --only to see it by itself.\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("0 tasks passed, 1 failed, 1 didn't run to the end in "),
        "{text}"
    );
}

#[test]
fn explains_a_log_file_it_cannot_write() {
    let output = axle!(
        &fixture("tasks"),
        &["run", "//#lint", "--log-file", "no-such-folder/run.log"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("couldn't write the log to no-such-folder"));
    assert_eq!(stdout(&output), "");
}

#[test]
fn refuses_a_root_script_that_starts_itself() {
    let bin = Path::new(env!("CARGO_BIN_EXE_axle"))
        .parent()
        .expect("a folder");
    let path = env::var_os("PATH").expect("a PATH");
    let paths = std::iter::once(bin.to_path_buf()).chain(env::split_paths(&path));
    let output = command(&fixture("tasks"), &["run", "//#loop"])
        .env("PATH", env::join_paths(paths).expect("a PATH"))
        .output()
        .expect("the axle binary runs");
    assert!(!output.status.success());
    assert!(
        stdout(&output).contains("//#loop starts axle, which would run //#loop again without end"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn explains_tasks_that_wait_for_each_other() {
    let output = axle!(&fixture("circle"), &["run", "build"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("@fixture/a#build → @fixture/b#build → @fixture/a#build"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn runs_scripts_in_a_single_package() {
    let dir = repo(&[(
        "package.json",
        r#"{ "name": "app", "scripts": { "build": "echo built" } }"#,
    )]);
    let output = axle!(dir.path(), &["run", "build"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("app#build  built"));
    let list = stdout(&axle!(dir.path(), &["list"]));
    assert!(
        list.contains("The repository is managed with npm."),
        "{list}"
    );
    assert!(list.contains("  Folder:      .\n"), "{list}");
}

#[test]
fn says_when_the_package_manager_is_missing() {
    let output = command(&fixture("tasks"), &["run", "build"])
        .env("PATH", "")
        .output()
        .expect("the axle binary runs");
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("this repository uses npm, which isn't installed"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn prints_errors_as_json_events_when_asked() {
    let output = axle!(&fixture("tasks"), &["run", "biuld", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        events(&stdout(&output)),
        [json!({
            "run": 1,
            "event": "error",
            "code": "unknown-task",
            "message": "no package has a script named biuld",
            "hint": "Did you mean build?"
        })]
    );
}

#[test]
fn warns_when_the_selected_packages_have_nothing_to_run() {
    let output = axle!(
        &fixture("tasks"),
        &["run", "test", "--filter", "@fixture/left"],
    );
    assert!(output.status.success());
    assert_eq!(stdout(&output), "Nothing to run.\n");
    assert!(stderr(&output).contains("none of the selected packages has a script named test"));
}

#[test]
fn explains_values_it_cannot_use() {
    for (args, message) in [
        (
            &["run", "build", "--concurrency", "0"][..],
            "'0' isn't a value for --concurrency",
        ),
        (
            &["run", "build", "--concurrency", "0%"][..],
            "'0%' isn't a value for --concurrency",
        ),
        (
            &["run", "build", "--log-order", "x"][..],
            "'x' isn't a value for --log-order",
        ),
        (&["run", "build", "--filter"][..], "--filter needs a value"),
        (
            &["run", "build", "--dry=xml"][..],
            "'xml' isn't a value for --dry\n",
        ),
        (&["run"][..], "no task was named"),
        (
            &["prune"][..],
            "axle prune needs <PACKAGE>...
",
        ),
        (
            &["import"][..],
            "axle import needs <REPOSITORY>
",
        ),
        (
            &["release", "add"][..],
            "axle release add needs --message\nhint: Run axle release add --help",
        ),
    ] {
        let output = axle!(&fixture("tasks"), args);
        assert_eq!(output.status.code(), Some(1));
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
    }
}

#[test]
fn prints_the_graph_in_each_format() {
    let graph = |format: &str| {
        stdout(&axle!(
            &fixture("tasks"),
            &["graph", "test", "--format", format],
        ))
    };
    assert_eq!(
        graph("text"),
        "@fixture/core#test\n@fixture/web#test after @fixture/core#test\n"
    );
    assert_eq!(
        graph("dot"),
        "digraph tasks {\n  \"@fixture/core#test\";\n  \"@fixture/web#test\";\n  \"@fixture/core#test\" -> \"@fixture/web#test\";\n}\n"
    );
    assert_eq!(
        graph("mermaid"),
        "graph LR\n  n0[\"@fixture/core#test\"]\n  n1[\"@fixture/web#test\"]\n  n0 --> n1\n"
    );
    let task = |package: &str, waits_for: &[&str]| {
        json!({
            "task": format!("{package}#test"),
            "package": package,
            "script": "test",
            "variant": null,
            "description": null,
            "folder": format!("packages/{}", package.trim_start_matches("@fixture/")),
            "persistent": false,
            "waitsFor": waits_for
        })
    };
    assert_eq!(
        serde_json::from_str::<Value>(&graph("json")).expect("JSON"),
        json!({
            "formatVersion": 1,
            "tasks": [
                task("@fixture/core", &[]),
                task("@fixture/web", &["@fixture/core#test"])
            ]
        })
    );
    let unknown = axle!(&fixture("tasks"), &["graph", "biuld", "--format=json"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert_eq!(
        serde_json::from_str::<Value>(&stdout(&unknown)).expect("JSON")["error"]["code"],
        "unknown-task"
    );
}

#[test]
fn prints_events_even_when_there_is_nothing_to_run() {
    let output = axle!(
        &fixture("tasks"),
        &["run", "test", "--filter", "@fixture/left", "--json"],
    );
    assert!(output.status.success());
    let names: Vec<Value> = events(&stdout(&output))
        .iter()
        .map(|event| event["event"].clone())
        .collect();
    assert_eq!(names, ["warning", "run-started", "run-finished"]);
}

#[cfg(windows)]
#[test]
fn keeps_exit_codes_larger_than_a_byte() {
    let dir = repo(&[(
        "package.json",
        r#"{ "name": "app", "scripts": { "big": "node -e \"process.exit(1000)\"" } }"#,
    )]);
    let output = axle!(dir.path(), &["run", "big"]);
    assert_eq!(output.status.code(), Some(1000));
}

#[cfg(windows)]
#[test]
fn finishes_while_a_task_leaves_a_program_running() {
    let dir = repo(&[(
        "package.json",
        r#"{ "name": "app", "scripts": { "build": "start /b ping -n 40 127.0.0.1 > NUL" } }"#,
    )]);
    let started = std::time::Instant::now();
    let output = axle!(dir.path(), &["run", "build"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(25),
        "{:?}",
        started.elapsed()
    );
}

#[cfg(windows)]
#[test]
fn stops_a_dev_server_when_axle_is_killed() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "app", "scripts": { "dev": "node -e \"require('fs').writeFileSync('pid', String(process.pid)); setInterval(() => {}, 1000)\"" } }"#,
        ),
        ("axle.toml", "[tasks.dev]\npersistent = true\n"),
    ]);
    let mut axle = command(dir.path(), &["run", "dev", "--ui", "stream"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("the axle binary runs");
    let file = dir.path().join("pid");
    let started = std::time::Instant::now();
    let pid = loop {
        if let Ok(pid) = fs::read_to_string(&file).map(|pid| pid.trim().to_owned())
            && !pid.is_empty()
        {
            break pid;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "the dev server never started"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    axle.kill().expect("axle is killed");
    axle.wait().expect("axle exits");
    let alive = || {
        let listed = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .expect("tasklist runs");
        String::from_utf8_lossy(&listed.stdout).contains(&pid)
    };
    let stopped = std::time::Instant::now();
    while alive() {
        if stopped.elapsed() > std::time::Duration::from_secs(10) {
            let _ = Command::new("taskkill").args(["/F", "/PID", &pid]).output();
            panic!("the dev server {pid} kept running");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[test]
fn names_the_root_apart_from_the_packages() {
    let output = axle!(
        &fixture("tasks"),
        &["run", "build", "//#lint", "--output-logs", "none"],
    );
    let text = stdout(&output);
    assert!(
        text.starts_with("Running build, lint in 4 packages and the root with npm"),
        "{text}"
    );
}

#[test]
fn prints_json_for_a_dry_run_with_json() {
    let plan = |dry: &[&str]| {
        let args = [&["run", "test"], dry].concat();
        stdout(&axle!(&fixture("tasks"), &args))
    };
    assert_eq!(plan(&["--dry", "--json"]), plan(&["--dry=json"]));
}

#[test]
fn prints_every_error_as_json_when_asked() {
    for args in [
        &["run", "biuld", "--dry=json"][..],
        &["run", "build", "--json", "--concurrency", "x"][..],
        &["run", "build", "--dry=json", "--nope"][..],
    ] {
        let output = axle!(&fixture("tasks"), args);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(stderr(&output), "");
        assert_eq!(events(&stdout(&output))[0]["event"], "error");
    }
    let passed_on = axle!(&fixture("tasks"), &["run", "--nope", "--", "--json"]);
    assert!(stderr(&passed_on).contains("unknown argument '--nope'"));
}

#[test]
fn escapes_quotes_in_the_graph() {
    let dir = repo(&[(
        "package.json",
        r#"{ "name": "app", "scripts": { "say\"hi": "echo hi" } }"#,
    )]);
    let graph = |format| {
        stdout(&axle!(
            dir.path(),
            &["graph", "say\"hi", "--format", format]
        ))
    };
    assert_eq!(graph("dot"), "digraph tasks {\n  \"app#say\\\"hi\";\n}\n");
    assert_eq!(graph("mermaid"), "graph LR\n  n0[\"app#say#quot;hi\"]\n");
}
