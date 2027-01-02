use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use axle_test_utils::{FakeCollector, Received, TempDir, axle, git_repo, stderr, stdout};
use serde_json::{Value, json};

fn shop(server: &str) -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "shop", "private": true, "workspaces": ["packages/*"], "packageManager": "npm@11.0.0" }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        (
            "axle.toml",
            &format!("[cache.remote]\nurl = \"{server}\"\nteam = \"web\"\n"),
        ),
        (
            "packages/ui/package.json",
            r#"{ "name": "ui", "scripts": { "build": "node -e \"console.log('ui is built')\"" } }"#,
        ),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "dependencies": { "ui": "*" }, "scripts": { "build": "node -e \"\"" } }"#,
        ),
    ])
}

fn local(dir: &Path) -> [(&'static str, String); 3] {
    [
        ("AXLE_CACHE", "local:rw,remote:off".to_owned()),
        (
            "AXLE_CACHE_DIR",
            dir.join(".axle/cache").display().to_string(),
        ),
        ("AXLE_REMOTE_CACHE_TOKEN", "a secret".to_owned()),
    ]
}

fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    let variables = local(dir);
    let variables: Vec<(&str, &str)> = variables
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    axle!(dir, args, &variables)
}

fn asked<'a>(received: &'a [Received], method: &str, path: &str) -> Vec<&'a Received> {
    received
        .iter()
        .filter(|request| request.method == method && request.path.starts_with(path))
        .collect()
}

fn result(order: u64, task: &str, status: &str, events: &Value) -> Value {
    json!({
        "order": order,
        "task": task,
        "status": status,
        "agent": "agent-one",
        "startedMs": 10,
        "finishedMs": 30,
        "events": events,
    })
}

fn build_that(finished: Value) -> FakeCollector {
    FakeCollector::routed(move |request| {
        if request.method == "POST" && request.path.starts_with("/v1/builds?") {
            return (
                "201 Created",
                json!({ "id": 7, "url": "https://cloud.example.com/acme/builds/7" }).to_string(),
            );
        }
        if request.path.starts_with("/v1/builds/7/finished") {
            return ("200 OK", finished.to_string());
        }
        ("404 Not Found", "{}".to_owned())
    })
}

#[test]
fn a_distributed_run_starts_a_build_and_prints_what_the_agents_ran() {
    let ran = json!([
        { "event": "task-started", "task": "ui#build", "hash": "abc" },
        { "event": "output", "task": "ui#build", "stream": "stdout", "line": "built by an agent" },
        { "event": "task-finished", "task": "ui#build", "status": "passed", "exitCode": 0, "durationMs": 20 },
    ]);
    let restored = json!([
        { "event": "cache-hit", "task": "web#build", "hash": "def", "savedMs": 4000, "source": "remote" },
        { "event": "task-finished", "task": "web#build", "status": "cached", "exitCode": 0, "durationMs": 1 },
    ]);
    let server = build_that(json!({
        "status": "passed",
        "agents": 1,
        "tasks": [
            result(1, "ui#build", "passed", &ran),
            result(2, "web#build", "cached", &restored),
        ],
    }));
    let dir = shop(&server.endpoint);
    let run = run(
        dir.path(),
        &["run", "build", "--distributed", "--build-key", "nightly-1"],
    );
    assert!(run.status.success(), "{}", stderr(&run));
    let printed = stdout(&run);
    assert!(printed.contains("built by an agent"), "{printed}");
    assert!(
        printed.contains("Running build in 2 packages with npm, on the build's agents."),
        "{printed}"
    );
    assert!(
        printed.contains("2 tasks passed") && printed.contains("1 from the cache, saving 4.0s"),
        "{printed}"
    );
    assert!(
        stderr(&run).contains("Build: https://cloud.example.com/acme/builds/7"),
        "{}",
        stderr(&run)
    );
    let received = server.received();
    let started = asked(&received, "POST", "/v1/builds?");
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].path, "/v1/builds?team=web");
    let body = &started[0].body;
    assert_eq!(body["protocol"], 1);
    assert_eq!(body["key"], "nightly-1");
    assert_eq!(body["command"], "axle run build");
    assert_eq!(body["ciUrl"], Value::Null);
    assert_eq!(body["keepGoing"], false);
    assert_eq!(
        body["tasks"],
        json!([
            { "task": "ui#build", "waitsFor": [] },
            { "task": "web#build", "waitsFor": ["ui#build"] },
        ])
    );
}

#[test]
fn a_distributed_run_fails_when_an_agent_s_task_failed() {
    let failed = json!([
        { "event": "output", "task": "ui#build", "stream": "stderr", "line": "it broke" },
        { "event": "task-finished", "task": "ui#build", "status": "failed", "exitCode": 3, "durationMs": 20 },
    ]);
    let server = build_that(json!({
        "status": "failed",
        "agents": 1,
        "tasks": [
            result(1, "ui#build", "failed", &failed),
            { "order": 2, "task": "web#build", "status": "skipped", "events": [] },
        ],
    }));
    let dir = shop(&server.endpoint);
    let run = run(
        dir.path(),
        &["run", "build", "--distributed", "--build-key", "nightly-2"],
    );
    assert_eq!(run.status.code(), Some(3), "{}", stderr(&run));
    let printed = format!("{}{}", stdout(&run), stderr(&run));
    assert!(printed.contains("it broke"), "{printed}");
    assert!(
        printed.contains("0 tasks passed, 1 failed, 1 didn't run to the end"),
        "{printed}"
    );
}

#[test]
fn an_agent_runs_the_tasks_it_is_given_and_sends_their_results() {
    let claims = AtomicUsize::new(0);
    let server = FakeCollector::routed(move |request| {
        if request.path.starts_with("/v1/builds/claim") {
            let answer = match claims.fetch_add(1, Ordering::SeqCst) {
                0 => json!({ "build": 7, "task": "ui#build" }),
                _ => json!({ "build": 7, "done": true, "status": "passed" }),
            };
            return ("200 OK", answer.to_string());
        }
        if request.path.starts_with("/v1/builds/7/finished") {
            return ("204 No Content", String::new());
        }
        ("404 Not Found", "{}".to_owned())
    });
    let dir = shop(&server.endpoint);
    let run = run(
        dir.path(),
        &[
            "agent",
            "--key",
            "nightly-3",
            "--name",
            "agent-one",
            "--only",
            "build",
            "--only",
            "test",
        ],
    );
    assert!(run.status.success(), "{}", stderr(&run));
    let printed = stdout(&run);
    assert!(printed.contains("ui#build passed"), "{printed}");
    assert!(
        printed.contains("The build passed. This agent ran 1 task."),
        "{printed}"
    );
    let received = server.received();
    let claimed = asked(&received, "POST", "/v1/builds/claim");
    assert_eq!(claimed.len(), 2);
    assert_eq!(
        claimed[0].body,
        json!({
            "protocol": 1, "key": "nightly-3", "agent": "agent-one", "only": ["build", "test"],
        })
    );
    let finished = asked(&received, "POST", "/v1/builds/7/finished");
    assert_eq!(finished.len(), 1);
    let body = &finished[0].body;
    assert_eq!(body["agent"], "agent-one");
    assert_eq!(body["task"], "ui#build");
    assert_eq!(body["status"], "passed");
    let events = body["events"].as_array().expect("a list of events");
    assert!(events.iter().all(|event| event["task"] == "ui#build"));
    assert!(events.iter().any(|event| event["event"] == "output"
        && event["line"] == "ui is built"
        && event["atMs"].is_u64()));
    assert_eq!(
        events.last().map(|event| &event["event"]),
        Some(&json!("task-finished"))
    );
}

#[test]
fn an_agent_gives_up_when_no_build_starts_in_time() {
    let server = FakeCollector::routed(|_| {
        (
            "404 Not Found",
            json!({ "error": "no build has this key" }).to_string(),
        )
    });
    let dir = shop(&server.endpoint);
    let run = run(dir.path(), &["agent", "--key", "missing", "--wait", "0"]);
    assert_eq!(run.status.code(), Some(1));
    let message = stderr(&run);
    assert!(
        message.contains("no build with the key missing started within"),
        "{message}"
    );
}

#[test]
fn an_azure_pipelines_run_is_the_build_s_key_and_page() {
    let server = build_that(json!({ "status": "passed", "agents": 1, "tasks": [] }));
    let dir = shop(&server.endpoint);
    let mut variables = local(dir.path()).to_vec();
    variables.extend([
        ("BUILD_BUILDID", "481".to_owned()),
        (
            "SYSTEM_COLLECTIONURI",
            "https://dev.azure.com/acme/".to_owned(),
        ),
        ("SYSTEM_TEAMPROJECT", "shop".to_owned()),
    ]);
    let variables: Vec<(&str, &str)> = variables
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let run = axle!(dir.path(), &["run", "build", "--distributed"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    let body = &asked(&received, "POST", "/v1/builds?")[0].body;
    assert_eq!(body["key"], "azure-481");
    assert_eq!(
        body["ciUrl"],
        "https://dev.azure.com/acme/shop/_build/results?buildId=481"
    );
}

#[test]
fn a_build_needs_a_key_and_a_server_that_runs_builds() {
    let server = FakeCollector::routed(|_| ("404 Not Found", String::new()));
    let dir = shop(&server.endpoint);
    let keyless = run(dir.path(), &["run", "build", "--distributed"]);
    assert_eq!(keyless.status.code(), Some(1));
    assert!(
        stderr(&keyless).contains("the build has no key for the agents to find it by"),
        "{}",
        stderr(&keyless)
    );
    let plain = run(
        dir.path(),
        &["run", "build", "--distributed", "--build-key", "nightly-4"],
    );
    assert_eq!(plain.status.code(), Some(1));
    assert!(
        stderr(&plain).contains("Axle couldn't start the build: the server doesn't run builds"),
        "{}",
        stderr(&plain)
    );
    let unlinked = git_repo(&[
        (
            "package.json",
            r#"{ "name": "shop", "private": true, "scripts": { "build": "node -e \"\"" }, "packageManager": "npm@11.0.0" }"#,
        ),
        ("axle.toml", ""),
    ]);
    let alone = run(unlinked.path(), &["agent", "--key", "nightly-4"]);
    assert_eq!(alone.status.code(), Some(1));
    assert!(
        stderr(&alone).contains("a distributed build needs a server that hands out its tasks"),
        "{}",
        stderr(&alone)
    );
}

fn tested(server: &str) -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "shop", "private": true, "workspaces": ["packages/*"], "packageManager": "npm@11.0.0" }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        (
            "axle.toml",
            &format!(
                "[cache.remote]\nurl = \"{server}\"\nteam = \"web\"\n\n[tasks.test]\narguments = [\"{{testFiles}}\"]\nsplit = true\n"
            ),
        ),
        (
            "packages/ui/package.json",
            r#"{ "name": "ui", "scripts": { "test": "node show.js" } }"#,
        ),
        (
            "packages/ui/show.js",
            "console.log('tested ' + process.argv.slice(2).join(' '))\n",
        ),
        (
            "packages/ui/src/long.test.js",
            "export const long = 'a longer test file'\n",
        ),
        ("packages/ui/src/short.test.js", "\n"),
    ])
}

#[test]
fn a_split_task_goes_out_in_pieces_and_comes_back_as_one() {
    let piece = |line: &str| {
        json!([
            { "event": "task-started", "task": "ui#test", "hash": "abc" },
            { "event": "output", "task": "ui#test", "stream": "stdout", "line": line },
            { "event": "task-finished", "task": "ui#test", "status": "passed", "exitCode": 0, "durationMs": 20 },
        ])
    };
    let server = build_that(json!({
        "status": "passed",
        "agents": 2,
        "tasks": [
            result(1, "ui#test 2/2", "passed", &piece("the second half")),
            result(2, "ui#test 1/2", "passed", &piece("the first half")),
        ],
    }));
    let dir = tested(&server.endpoint);
    let run = run(
        dir.path(),
        &[
            "run",
            "test",
            "--distributed",
            "--split",
            "2",
            "--build-key",
            "nightly-5",
        ],
    );
    assert!(run.status.success(), "{}", stderr(&run));
    let printed = stdout(&run);
    assert!(
        printed.contains("the first half") && printed.contains("the second half"),
        "{printed}"
    );
    assert!(printed.contains("1 task passed"), "{printed}");
    let received = server.received();
    let started = asked(&received, "POST", "/v1/builds?");
    assert_eq!(
        started[0].body["tasks"],
        json!([
            { "task": "ui#test 1/2", "shard": "1/2", "waitsFor": [] },
            { "task": "ui#test 2/2", "shard": "2/2", "waitsFor": [] },
        ])
    );
}

#[test]
fn an_agent_runs_its_piece_of_a_split_task() {
    let claims = AtomicUsize::new(0);
    let server = FakeCollector::routed(move |request| {
        if request.path.starts_with("/v1/builds/claim") {
            let answer = match claims.fetch_add(1, Ordering::SeqCst) {
                0 => json!({ "build": 7, "task": "ui#test 2/3", "shard": "2/3" }),
                1 => json!({ "build": 7, "task": "ui#test 3/3", "shard": "3/3" }),
                _ => json!({ "build": 7, "done": true, "status": "passed" }),
            };
            return ("200 OK", answer.to_string());
        }
        if request.path.starts_with("/v1/builds/7/finished") {
            return ("204 No Content", String::new());
        }
        ("404 Not Found", "{}".to_owned())
    });
    let dir = tested(&server.endpoint);
    let run = run(
        dir.path(),
        &["agent", "--key", "nightly-6", "--name", "agent-one"],
    );
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    let finished = asked(&received, "POST", "/v1/builds/7/finished");
    assert_eq!(finished.len(), 2);
    let lines = |body: &Value| -> Vec<String> {
        body["events"]
            .as_array()
            .expect("a list of events")
            .iter()
            .filter(|event| event["event"] == "output")
            .filter_map(|event| event["line"].as_str().map(str::to_owned))
            .collect()
    };
    assert_eq!(finished[0].body["task"], "ui#test 2/3");
    assert_eq!(finished[0].body["status"], "passed");
    assert!(
        lines(&finished[0].body).contains(&"tested src/short.test.js".to_owned()),
        "{}",
        finished[0].body
    );
    assert_eq!(finished[1].body["task"], "ui#test 3/3");
    assert_eq!(finished[1].body["status"], "passed");
    assert_eq!(lines(&finished[1].body), Vec::<String>::new());
}
