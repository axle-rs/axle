use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};

use axle_test_utils::{FakeCollector, Received, TempDir, axle, git, git_repo, stderr, stdout};

fn shop(remote: &str) -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "shop", "private": true, "workspaces": ["packages/*"], "packageManager": "npm@11.0.0" }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        ("axle.toml", remote),
        (
            "packages/ui/package.json",
            r#"{ "name": "ui", "scripts": { "build": "node -e \"\"" } }"#,
        ),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "dependencies": { "ui": "*" }, "scripts": { "build": "node -e \"\"" } }"#,
        ),
    ])
}

fn linked(server: &FakeCollector) -> TempDir {
    shop(&format!(
        "[cache.remote]\nurl = \"{}\"\nteam = \"web\"\nreports = true\n",
        server.endpoint
    ))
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

fn header<'a>(received: &'a Received, name: &str) -> Option<&'a str> {
    received
        .headers
        .iter()
        .find(|(found, _)| found.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

#[test]
fn sends_a_report_of_each_run_to_the_server() {
    let server = FakeCollector::start();
    let dir = linked(&server);
    let _ = git(
        dir.path(),
        &["remote", "add", "origin", "git@github.com:acme/shop.git"],
    );
    let variables = local(dir.path());
    let variables: Vec<(&str, &str)> = variables
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let run = axle!(dir.path(), &["run", "build"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(stderr(&run), "");
    let received = server.received();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].path, "/v1/runs?team=web");
    assert_eq!(
        header(&received[0], "authorization"),
        Some("Bearer a secret")
    );
    let body = &received[0].body;
    assert_eq!(body["repository"], "acme/shop");
    assert_eq!(body["url"], "https://github.com/acme/shop");
    assert_eq!(
        body["branch"],
        git(dir.path(), &["symbolic-ref", "--short", "HEAD"]).trim()
    );
    assert_eq!(
        body["commit"],
        git(dir.path(), &["rev-parse", "HEAD"]).trim()
    );
    assert_eq!(body["message"], "start");
    assert_eq!(
        body["author"],
        git(dir.path(), &["log", "-1", "--format=%an"]).trim()
    );
    assert_eq!(body["pullRequest"], serde_json::Value::Null);
    assert_eq!(body["build"], serde_json::Value::Null);
    assert_eq!(body["ci"], false);
    assert_eq!(body["report"]["title"], "axle run build");
    let tasks = body["report"]["tasks"].as_array().expect("a list of tasks");
    assert_eq!(tasks.len(), 2);
    assert!(tasks.iter().all(|task| task["status"] == "passed"));
    assert!(!dir.path().join(".axle/runs").exists());
}

#[test]
fn names_the_repository_after_its_folder_without_a_remote() {
    let server = FakeCollector::start();
    let dir = linked(&server);
    let variables = local(dir.path());
    let variables: Vec<(&str, &str)> = variables
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let run = axle!(dir.path(), &["run", "build"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    let folder = dir
        .path()
        .file_name()
        .expect("a folder name")
        .to_string_lossy()
        .into_owned();
    let received = server.received();
    assert_eq!(received[0].body["repository"], folder);
    assert_eq!(received[0].body["url"], serde_json::Value::Null);
}

#[test]
fn takes_the_repository_branch_and_pull_request_from_ci() {
    let server = FakeCollector::start();
    let dir = shop("");
    let cache = dir.path().join(".axle/cache").display().to_string();
    let variables = [
        ("AXLE_CACHE", "local:rw,remote:off"),
        ("AXLE_CACHE_DIR", cache.as_str()),
        ("AXLE_REMOTE_CACHE_URL", server.endpoint.as_str()),
        ("AXLE_REMOTE_CACHE_REPORTS", "true"),
        ("CI", "true"),
        ("GITHUB_REPOSITORY", "acme/storefront"),
        ("GITHUB_SERVER_URL", "https://github.com"),
        ("GITHUB_HEAD_REF", "fix/cart"),
        ("GITHUB_REF_NAME", "12/merge"),
        ("GITHUB_REF", "refs/pull/12/merge"),
        ("GITHUB_SHA", "0123456789abcdef"),
    ];
    let run = axle!(dir.path(), &["run", "build"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].path, "/v1/runs?team=default");
    assert_eq!(header(&received[0], "authorization"), None);
    let body = &received[0].body;
    assert_eq!(body["repository"], "acme/storefront");
    assert_eq!(body["url"], "https://github.com/acme/storefront");
    assert_eq!(body["branch"], "fix/cart");
    assert_eq!(body["commit"], "0123456789abcdef");
    assert_eq!(body["pullRequest"], 12);
    assert_eq!(body["ci"], true);
}

#[test]
fn takes_the_repository_branch_and_pull_request_from_azure_pipelines() {
    let server = FakeCollector::start();
    let dir = shop("");
    let cache = dir.path().join(".axle/cache").display().to_string();
    let variables = [
        ("AXLE_CACHE", "local:rw,remote:off"),
        ("AXLE_CACHE_DIR", cache.as_str()),
        ("AXLE_REMOTE_CACHE_URL", server.endpoint.as_str()),
        ("AXLE_REMOTE_CACHE_REPORTS", "true"),
        ("CI", "true"),
        (
            "BUILD_REPOSITORY_URI",
            "https://acme@dev.azure.com/acme/shop/_git/storefront",
        ),
        ("BUILD_SOURCEBRANCH", "refs/pull/12/merge"),
        ("SYSTEM_PULLREQUEST_SOURCEBRANCH", "refs/heads/fix/cart"),
        ("SYSTEM_PULLREQUEST_PULLREQUESTID", "12"),
        ("BUILD_SOURCEVERSION", "0123456789abcdef"),
    ];
    let run = axle!(dir.path(), &["run", "build"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    let body = &received[0].body;
    assert_eq!(body["repository"], "shop/storefront");
    assert_eq!(
        body["url"],
        "https://dev.azure.com/acme/shop/_git/storefront"
    );
    assert_eq!(body["branch"], "fix/cart");
    assert_eq!(body["commit"], "0123456789abcdef");
    assert_eq!(body["pullRequest"], 12);
}

#[test]
fn leaves_the_credentials_of_the_remote_out_of_the_report() {
    let server = FakeCollector::start();
    let dir = linked(&server);
    let _ = git(
        dir.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://someone:secret@gitlab.example.com/acme/shop.git",
        ],
    );
    let variables = local(dir.path());
    let variables: Vec<(&str, &str)> = variables
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let run = axle!(dir.path(), &["run", "build"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    let received = server.received();
    assert_eq!(received[0].body["repository"], "acme/shop");
    assert_eq!(
        received[0].body["url"],
        "https://gitlab.example.com/acme/shop"
    );
    assert!(!received[0].body.to_string().contains("secret"));
}

#[test]
fn sends_nothing_unless_reports_is_on() {
    let server = FakeCollector::start();
    let dir = shop(&format!("[cache.remote]\nurl = \"{}\"\n", server.endpoint));
    let variables = local(dir.path());
    let mut variables: Vec<(&str, &str)> = variables
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let run = axle!(dir.path(), &["run", "build"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(server.received().is_empty());
    let on = linked(&server);
    variables.push(("AXLE_REMOTE_CACHE_REPORTS", "false"));
    let run = axle!(on.path(), &["run", "build"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(server.received().is_empty());
}

#[test]
fn warns_and_passes_when_the_report_cannot_be_sent() {
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
        format!(
            "http://{}",
            listener.local_addr().expect("the listener has an address")
        )
    };
    let dir = shop(&format!(
        "[cache.remote]\nurl = \"{closed}\"\nreports = true\n"
    ));
    let variables = local(dir.path());
    let variables: Vec<(&str, &str)> = variables
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let run = axle!(dir.path(), &["run", "build"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    let warned = stderr(&run);
    assert!(
        warned.contains(&format!(
            "warning: Axle couldn't send the run's report to {closed}: "
        )),
        "{warned}"
    );
    assert!(
        warned.contains("The tasks' results aren't affected."),
        "{warned}"
    );
}

#[test]
fn link_turns_reports_on_when_asked() {
    let dir = shop("");
    let linked = axle!(
        dir.path(),
        &["link", "https://cloud.example.com", "--reports"]
    );
    assert!(linked.status.success(), "{}", stderr(&linked));
    assert!(
        stdout(&linked).contains("A report of each run goes there too."),
        "{}",
        stdout(&linked)
    );
    let config = std::fs::read_to_string(dir.path().join("axle.toml")).expect("axle.toml");
    assert_eq!(
        config,
        "[cache.remote]\nurl = \"https://cloud.example.com\"\nreports = true\n"
    );
}

struct Asked {
    request: String,
    authorization: Option<String>,
    body: String,
}

fn ci(answers: usize) -> (String, Receiver<Asked>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
    let address = format!(
        "http://{}",
        listener.local_addr().expect("the listener has an address")
    );
    let (sender, asked) = channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(answers) {
            let mut stream = stream.expect("a connection");
            let mut reader = BufReader::new(stream.try_clone().expect("a second handle"));
            let mut request = String::new();
            reader.read_line(&mut request).expect("a request line");
            let (mut length, mut authorization) = (0, None);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("a header line");
                let Some((name, value)) = line.split_once(':') else {
                    break;
                };
                match name.to_ascii_lowercase().as_str() {
                    "content-length" => length = value.trim().parse().expect("a length"),
                    "authorization" => authorization = Some(value.trim().to_owned()),
                    _ => {}
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).expect("the body");
            let answer = if request.starts_with("GET /identity") {
                r#"{"value":"the identity"}"#
            } else if request.starts_with("POST /v1/token") {
                r#"{"token":"a short-lived token","expiresIn":21600}"#
            } else {
                "{}"
            };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
                answer.len()
            )
            .expect("an answer");
            let _ = sender.send(Asked {
                request: request.trim().trim_end_matches(" HTTP/1.1").to_owned(),
                authorization,
                body: String::from_utf8(body).expect("text"),
            });
        }
    });
    (address, asked)
}

#[test]
fn exchanges_the_ci_s_identity_for_a_token_when_none_is_set() {
    let (server, asked) = ci(3);
    let dir = shop(&format!(
        "[cache.remote]\nurl = \"{server}/\"\nreports = true\n"
    ));
    let cache = dir.path().join(".axle/cache").display().to_string();
    let request = format!("{server}/identity?api-version=2.0");
    let variables = [
        ("AXLE_CACHE", "local:rw,remote:off"),
        ("AXLE_CACHE_DIR", cache.as_str()),
        ("ACTIONS_ID_TOKEN_REQUEST_URL", request.as_str()),
        ("ACTIONS_ID_TOKEN_REQUEST_TOKEN", "the request token"),
    ];
    let run = axle!(dir.path(), &["run", "build"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(stderr(&run), "");
    let asked: Vec<Asked> = asked.iter().collect();
    let audience = server.replace(':', "%3A").replace('/', "%2F");
    assert_eq!(
        asked[0].request,
        format!("GET /identity?api-version=2.0&audience={audience}")
    );
    assert_eq!(
        asked[0].authorization.as_deref(),
        Some("Bearer the request token")
    );
    assert_eq!(asked[1].request, "POST /v1/token?team=default");
    assert_eq!(asked[1].authorization, None);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&asked[1].body).expect("JSON"),
        serde_json::json!({ "token": "the identity" })
    );
    assert_eq!(asked[2].request, "POST /v1/runs?team=default");
    assert_eq!(
        asked[2].authorization.as_deref(),
        Some("Bearer a short-lived token")
    );
}

#[test]
fn a_token_that_is_set_is_used_without_asking_the_ci() {
    let (server, asked) = ci(1);
    let dir = shop(&format!(
        "[cache.remote]\nurl = \"{server}\"\nreports = true\n"
    ));
    let cache = dir.path().join(".axle/cache").display().to_string();
    let variables = [
        ("AXLE_CACHE", "local:rw,remote:off"),
        ("AXLE_CACHE_DIR", cache.as_str()),
        ("AXLE_REMOTE_CACHE_TOKEN", "a secret"),
        ("AXLE_REMOTE_CACHE_ID_TOKEN", "an identity"),
    ];
    let run = axle!(dir.path(), &["run", "build"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    let asked: Vec<Asked> = asked.iter().collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].request, "POST /v1/runs?team=default");
    assert_eq!(asked[0].authorization.as_deref(), Some("Bearer a secret"));
}

fn talkative(server: &FakeCollector, logs: &str) -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "shop", "private": true, "workspaces": ["packages/*"], "packageManager": "npm@11.0.0" }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        (
            "axle.toml",
            &format!(
                "[cache.remote]\nurl = \"{}\"\nreports = true\n{logs}",
                server.endpoint
            ),
        ),
        (
            "packages/ui/package.json",
            r#"{ "name": "ui", "scripts": { "build": "node -e \"console.log('built the ui')\"" } }"#,
        ),
    ])
}

#[test]
fn sends_each_task_s_output_only_when_logs_is_on() {
    let output = |logs: &str| {
        let server = FakeCollector::start();
        let dir = talkative(&server, logs);
        let variables = local(dir.path());
        let variables: Vec<(&str, &str)> = variables
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        let run = axle!(dir.path(), &["run", "build"], &variables);
        assert!(run.status.success(), "{}", stderr(&run));
        server.received()[0].body["report"]["tasks"][0].clone()
    };
    let quiet = output("");
    assert_eq!(quiet.get("output"), None);
    let sent = output("logs = true\n");
    assert!(
        sent["output"]
            .as_str()
            .expect("the task's output")
            .contains("built the ui"),
        "{sent}"
    );
    assert_eq!(sent["outputCut"], false);
}

#[test]
fn shows_the_link_the_server_answers_with_and_writes_its_summary_for_github() {
    let server = FakeCollector::answering(
        r#"{ "id": 7, "url": "https://cloud.example/acme/runs/7", "summary": "1 of 1 tasks from cache" }"#,
    );
    let dir = talkative(&server, "");
    let summary = dir.path().join("step-summary.md");
    let mut variables = local(dir.path()).to_vec();
    variables.push((
        "GITHUB_STEP_SUMMARY",
        summary.to_string_lossy().into_owned(),
    ));
    let variables: Vec<(&str, &str)> = variables
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let run = axle!(dir.path(), &["run", "build"], &variables);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(
        stderr(&run).contains("Run report: https://cloud.example/acme/runs/7"),
        "{}",
        stderr(&run)
    );
    assert_eq!(
        std::fs::read_to_string(summary).expect("the step summary"),
        "1 of 1 tasks from cache\n"
    );
}
