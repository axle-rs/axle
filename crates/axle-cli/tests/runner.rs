use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use axle_test_utils::{FakeCollector, Received, TempDir, axle, git_repo, repo, stderr, stdout};
use serde_json::{Value, json};

fn shop(ci: &str) -> TempDir {
    git_repo(&[
        ("axle.toml", ci),
        (
            "package.json",
            r#"{ "name": "shop", "private": true, "workspaces": ["packages/*"], "packageManager": "npm@11.0.0" }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        (
            "packages/ui/package.json",
            r#"{ "name": "ui", "scripts": { "build": "node -e \"console.log('ui is built')\"" } }"#,
        ),
    ])
}

fn ci(setup: &str, after: &str) -> String {
    format!(
        "[ci]\nsetup = '''{setup}'''\ntasks = [\"build\"]\nafter = ['''{after}''']\nmachines = 2\nbranches = [\"main\"]\n"
    )
}

fn job(source: &Path, first: bool) -> Value {
    json!({
        "job": 5,
        "build": 7,
        "key": "ci-0a1b",
        "repository": "acme/shop",
        "clone": { "url": source.display().to_string(), "token": null },
        "commit": null,
        "branch": null,
        "first": first,
    })
}

fn pipeline(job: Value, beat: Value) -> FakeCollector {
    planned(job, beat, json!({ "run": true }))
}

fn planned(job: Value, beat: Value, plan: Value) -> FakeCollector {
    let (claims, tasks) = (AtomicUsize::new(0), AtomicUsize::new(0));
    FakeCollector::routed(move |request| {
        let path = request.path.as_str();
        let post = request.method == "POST";
        if path.starts_with("/v1/runners/claim") {
            let answer = match claims.fetch_add(1, Ordering::SeqCst) {
                0 => job.clone(),
                _ => json!({ "wait": true }),
            };
            return ("200 OK", answer.to_string());
        }
        if path.starts_with("/v1/jobs/5/plan") {
            return ("200 OK", plan.to_string());
        }
        if path.starts_with("/v1/jobs/5/survey") && !plan["survey"].is_null() {
            return ("200 OK", plan["survey"].to_string());
        }
        if path.starts_with("/v1/jobs/5/beat") {
            return ("200 OK", beat.to_string());
        }
        if path.starts_with("/v1/jobs/5/finished") {
            return ("204 No Content", String::new());
        }
        if post && path.starts_with("/v1/builds?") {
            return ("201 Created", json!({ "id": 7 }).to_string());
        }
        if path.starts_with("/v1/builds/claim") {
            let answer = match tasks.fetch_add(1, Ordering::SeqCst) {
                0 => json!({ "build": 7, "task": "ui#build" }),
                _ => json!({ "build": 7, "done": true, "status": "passed" }),
            };
            return ("200 OK", answer.to_string());
        }
        if post && path.starts_with("/v1/builds/7/finished") {
            return ("204 No Content", String::new());
        }
        if path.starts_with("/v1/builds/7/finished") {
            let ran = json!([
                { "event": "task-started", "task": "ui#build", "hash": "abc" },
                { "event": "task-finished", "task": "ui#build", "status": "passed", "exitCode": 0, "durationMs": 20 },
            ]);
            let answer = json!({
                "status": "passed",
                "agents": 1,
                "tasks": [{
                    "order": 1, "task": "ui#build", "status": "passed", "agent": "box-1",
                    "startedMs": 10, "finishedMs": 30, "events": ran,
                }],
            });
            return ("200 OK", answer.to_string());
        }
        ("404 Not Found", "{}".to_owned())
    })
}

fn run(work: &Path, server: &str, more: &[&str]) -> std::process::Output {
    let cache = work.join("cache").display().to_string();
    let folder = work.join("jobs").display().to_string();
    let args: Vec<&str> = [
        "runner", "--url", server, "--name", "box-1", "--dir", &folder,
    ]
    .into_iter()
    .chain(more.iter().copied())
    .collect();
    axle!(
        work,
        &args,
        &[
            ("AXLE_CACHE", "local:rw,remote:off"),
            ("AXLE_CACHE_DIR", cache.as_str()),
            ("AXLE_REMOTE_CACHE_TOKEN", "a secret"),
        ]
    )
}

fn asked<'a>(received: &'a [Received], path: &str) -> Vec<&'a Received> {
    received
        .iter()
        .filter(|request| request.method == "POST" && request.path.starts_with(path))
        .collect()
}

fn printed(received: &[Received]) -> Vec<String> {
    asked(received, "/v1/jobs/5/")
        .into_iter()
        .flat_map(|request| {
            request.body["lines"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|line| line["line"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_runner_checks_the_code_out_sets_it_up_and_runs_the_build() {
    let source = shop(&ci(
        "node -e \"console.log('set up')\"",
        "node -e \"console.log('published')\"",
    ));
    let server = pipeline(job(source.path(), true), json!({ "stop": false }));
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--once"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(
        stdout(&run).contains("The runner ran 1 job."),
        "{}",
        stdout(&run)
    );
    let received = server.received();
    let claimed = asked(&received, "/v1/runners/claim");
    assert_eq!(claimed[0].body["protocol"], 1);
    assert_eq!(claimed[0].body["runner"], "box-1");
    assert_eq!(claimed[0].body["job"], Value::Null);
    let started = asked(&received, "/v1/builds?");
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].body["key"], "ci-0a1b");
    assert_eq!(started[0].body["command"], "axle run build");
    assert_eq!(started[0].body["repository"], "acme/shop");
    assert_eq!(
        asked(&received, "/v1/builds/claim")[0].body["key"],
        "ci-0a1b"
    );
    let finished = asked(&received, "/v1/jobs/5/finished");
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0].body["runner"], "box-1");
    assert_eq!(finished[0].body["status"], "passed");
    let used = &finished[0].body["usage"][0];
    assert!(used["atMs"].is_u64(), "{used}");
    assert!(
        (0.0..=100.0).contains(&used["cpu"].as_f64().unwrap_or(-1.0)),
        "{used}"
    );
    assert!(used["memory"].as_u64() > Some(0), "{used}");
    assert!(
        used["memoryTotal"].as_u64() >= used["memory"].as_u64(),
        "{used}"
    );
    assert!(used["cores"].as_u64() >= Some(1), "{used}");
    let survey = asked(&received, "/v1/jobs/5/survey");
    assert_eq!(survey.len(), 1);
    assert_eq!(survey[0].body["runner"], "box-1");
    assert_eq!(survey[0].body["boundaries"]["projects"], 1);
    assert_eq!(survey[0].body["boundaries"]["problems"], json!([]));
    let names: Vec<&str> = survey[0].body["graph"]["projects"]
        .as_array()
        .expect("the projects")
        .iter()
        .filter_map(|project| project["name"].as_str())
        .collect();
    assert_eq!(names, ["ui"]);
    let plan = asked(&received, "/v1/jobs/5/plan");
    assert_eq!(plan.len(), 1);
    assert_eq!(
        plan[0].body,
        json!({
            "runner": "box-1",
            "setup": "node -e \"console.log('set up')\"",
            "prepare": [],
            "size": null,
            "image": null,
            "tasks": "build",
            "after": ["node -e \"console.log('published')\""],
            "machines": 2,
            "pools": [],
            "branches": ["main"],
            "pullRequests": true,
        })
    );
    let lines = printed(&received);
    assert!(lines.iter().any(|line| line == "set up"), "{lines:?}");
    assert_eq!(
        lines.last().map(String::as_str),
        Some("published"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line == "$ axle run build --distributed"),
        "{lines:?}"
    );
    assert!(!work.path().join("jobs/axle-job-5").exists());
}

#[test]
fn a_setup_command_that_fails_fails_the_job_before_the_build_starts() {
    let source = shop(&ci("node -e \"process.exit(3)\"", "node -e \"\""));
    let server = pipeline(job(source.path(), true), json!({ "stop": false }));
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--job", "5"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    assert_eq!(asked(&received, "/v1/runners/claim")[0].body["job"], 5);
    assert!(asked(&received, "/v1/builds?").is_empty());
    assert_eq!(
        asked(&received, "/v1/jobs/5/finished")[0].body["status"],
        "failed"
    );
}

#[test]
fn a_runner_stops_a_job_when_the_server_says_the_build_was_stopped() {
    let source = shop(&ci(
        "node -e \"setTimeout(() => {}, 60000)\"",
        "node -e \"\"",
    ));
    let server = pipeline(job(source.path(), true), json!({ "stop": true }));
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--once"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    assert_eq!(
        asked(&received, "/v1/jobs/5/finished")[0].body["status"],
        "stopped"
    );
}

#[test]
fn a_build_prepares_side_by_side_with_the_variables_ci_sets() {
    let said = "node -e \"console.log(process.env.FLAVOR + ' ' + process.argv[1])\"";
    let source = shop(&format!(
        "[ci]\nprepare = ['''{said} one''', '''{said} two''']\nsetup = '''{said} three'''\nenv = {{ FLAVOR = \"mint\" }}\nsize = \"large\"\nimage = \"node-24\"\ntasks = [\"build\"]\n"
    ));
    let server = pipeline(job(source.path(), true), json!({ "stop": false }));
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--once"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    assert_eq!(
        asked(&received, "/v1/jobs/5/finished")[0].body["status"],
        "passed"
    );
    let plan = &asked(&received, "/v1/jobs/5/plan")[0].body;
    assert_eq!(plan["prepare"].as_array().map(Vec::len), Some(2));
    assert_eq!(plan["size"], "large");
    assert_eq!(plan["image"], "node-24");
    let lines = printed(&received);
    let at = |line: &str| lines.iter().position(|one| one == line);
    assert!(
        at("mint one").is_some() && at("mint two").is_some(),
        "{lines:?}"
    );
    assert!(
        at("mint three") > at("mint one").max(at("mint two")),
        "{lines:?}"
    );
}

#[test]
fn a_command_that_prints_nothing_for_too_long_is_stopped() {
    let source = shop(
        "[ci]\nsetup = '''node -e \"setTimeout(() => {}, 60000)\"'''\nsilence = \"1s\"\ntasks = [\"build\"]\n",
    );
    let server = pipeline(job(source.path(), true), json!({ "stop": false }));
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--once"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    assert_eq!(
        asked(&received, "/v1/jobs/5/finished")[0].body["status"],
        "failed"
    );
    let lines = printed(&received);
    for expected in [
        "error: nothing was printed for 1s, so the command was stopped",
        "hint: Find why it hangs, or raise silence under [ci] in axle.toml.",
    ] {
        assert!(lines.iter().any(|line| line == expected), "{lines:?}");
    }
}

#[test]
fn a_command_after_the_tasks_that_fails_fails_the_job() {
    let source = shop(&ci("node -e \"\"", "node -e \"process.exit(4)\""));
    let server = pipeline(job(source.path(), true), json!({ "stop": false }));
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--once"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    assert_eq!(asked(&received, "/v1/builds?").len(), 1);
    assert_eq!(
        asked(&received, "/v1/jobs/5/finished")[0].body["status"],
        "failed"
    );
}

#[test]
fn a_machine_that_isn_t_the_first_only_sets_up_and_joins() {
    let source = shop(&ci(
        "node -e \"console.log('set up')\"",
        "node -e \"console.log('published')\"",
    ));
    let server = pipeline(job(source.path(), false), json!({ "stop": false }));
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--once"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    assert!(asked(&received, "/v1/jobs/5/plan").is_empty());
    assert!(asked(&received, "/v1/jobs/5/survey").is_empty());
    assert!(asked(&received, "/v1/builds?").is_empty());
    assert_eq!(
        asked(&received, "/v1/jobs/5/finished")[0].body["status"],
        "passed"
    );
    let lines = printed(&received);
    assert!(lines.iter().any(|line| line == "set up"), "{lines:?}");
    assert!(!lines.iter().any(|line| line == "published"), "{lines:?}");
}

#[test]
fn a_build_the_server_leaves_out_stops_before_setup() {
    let source = shop(&ci("node -e \"console.log('set up')\"", "node -e \"\""));
    let server = planned(
        job(source.path(), true),
        json!({ "stop": false }),
        json!({ "run": false, "reason": "The [ci] section of axle.toml doesn't build this branch." }),
    );
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--once"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    assert_eq!(
        asked(&received, "/v1/jobs/5/finished")[0].body["status"],
        "stopped"
    );
    let lines = printed(&received);
    assert!(
        lines
            .iter()
            .any(|line| line == "The [ci] section of axle.toml doesn't build this branch."),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|line| line == "set up"), "{lines:?}");
}

#[test]
fn a_build_that_breaks_an_enforced_rule_fails_before_its_tasks_run() {
    let source = shop(&ci("node -e \"console.log('set up')\"", "node -e \"\""));
    let broken = "web uses react, which the rule \"No React\" doesn't allow";
    let server = planned(
        job(source.path(), true),
        json!({ "stop": false }),
        json!({ "run": true, "survey": { "fail": true, "count": 1, "problems": [broken] } }),
    );
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--once"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    assert_eq!(
        asked(&received, "/v1/jobs/5/finished")[0].body["status"],
        "failed"
    );
    assert!(asked(&received, "/v1/builds?").is_empty());
    let lines = printed(&received);
    for expected in [
        "set up",
        broken,
        "error: this build breaks 1 of the organization's enforced rule",
        "hint: Fix what is listed above, or ask an owner of the organization to change the rule.",
    ] {
        assert!(lines.iter().any(|line| line == expected), "{lines:?}");
    }
}

#[test]
fn a_repository_without_a_ci_section_fails_the_job_and_says_why() {
    let source = shop("");
    let server = pipeline(job(source.path(), true), json!({ "stop": false }));
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--once"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    assert!(asked(&received, "/v1/jobs/5/plan").is_empty());
    assert_eq!(
        asked(&received, "/v1/jobs/5/finished")[0].body["status"],
        "failed"
    );
    let lines = printed(&received);
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("error: axle.toml has no [ci] section that names tasks")),
        "{lines:?}"
    );
}

#[test]
fn a_job_that_is_no_longer_waiting_ends_a_runner_started_for_it() {
    let server = FakeCollector::routed(|_| ("200 OK", json!({ "wait": true }).to_string()));
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--job", "5"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(
        stdout(&run).contains("That job is no longer waiting for a machine."),
        "{}",
        stdout(&run)
    );
}

#[test]
fn a_runner_needs_a_server_that_takes_its_token() {
    let work = repo(&[]);
    let nowhere = axle!(work.path(), &["runner", "--once"]);
    assert_eq!(nowhere.status.code(), Some(1));
    assert!(
        stderr(&nowhere).contains("the runner has no server to take jobs from"),
        "{}",
        stderr(&nowhere)
    );
    let server = FakeCollector::routed(|_| {
        (
            "401 Unauthorized",
            json!({ "error": "the token isn't known" }).to_string(),
        )
    });
    let refused = run(work.path(), &server.endpoint, &["--once"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        stderr(&refused)
            .contains("the server gave the runner no job: the server refused the token"),
        "{}",
        stderr(&refused)
    );
}

#[test]
fn a_job_with_a_token_of_its_own_uses_it_for_the_cache() {
    let source = shop(&ci(
        "node -e \"console.log('token: ' + process.env.AXLE_REMOTE_CACHE_TOKEN)\"",
        "node -e \"console.log('published')\"",
    ));
    let mut job = job(source.path(), true);
    job["cacheToken"] = json!("only for this job");
    let server = pipeline(job, json!({ "stop": false }));
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--once"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    let printed = printed(&received);
    assert!(
        printed.contains(&"token: only for this job".to_owned()),
        "{printed:?}"
    );
    let started = asked(&received, "/v1/builds?");
    let sent = |request: &Received| {
        request.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("authorization") && value == "Bearer only for this job"
        })
    };
    assert!(sent(started[0]), "{:?}", started[0].headers);
    assert!(!sent(asked(&received, "/v1/jobs/5/finished")[0]));
}

#[test]
fn a_job_of_a_pool_takes_only_the_tasks_its_pool_names() {
    let source = shop(&ci(
        "node -e \"console.log('set up')\"",
        "node -e \"console.log('published')\"",
    ));
    let mut job = job(source.path(), true);
    job["only"] = json!(["build"]);
    let server = pipeline(job, json!({ "stop": false }));
    let work = repo(&[]);
    let run = run(work.path(), &server.endpoint, &["--once"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    let claimed = asked(&received, "/v1/builds/claim");
    assert_eq!(claimed[0].body["agent"], "box-1");
    assert_eq!(claimed[0].body["only"], json!(["build"]));
}
