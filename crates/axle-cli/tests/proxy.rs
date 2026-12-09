use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Stdio;
use std::time::{Duration, Instant};

use axle_test_utils::{axle, axle_command, git_repo, stderr, stdout};

const SERVER: &str = "require('http').createServer((request, response) => { response.end('web ' + request.url + ' ' + request.headers['x-forwarded-host']); setTimeout(() => process.exit(0), 100) }).listen(Number(process.argv[2]), '127.0.0.1')";

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("a port is free")
        .local_addr()
        .expect("an address")
        .port()
}

fn get(port: u16, path: &str) -> Option<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n"
    )
    .ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    Some(answer)
}

#[test]
fn serves_the_dev_servers_of_a_run_on_one_address() {
    let (proxy, web) = (free_port(), free_port());
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "shop", "private": true, "workspaces": ["packages/*"], "packageManager": "npm@11.0.0" }"#,
        ),
        ("packages/web/server.js", SERVER),
        (
            "packages/web/package.json",
            &format!(r#"{{ "name": "web", "scripts": {{ "dev": "node server.js {web}" }} }}"#),
        ),
        (
            "axle.toml",
            &format!(
                "[tasks.dev]\npersistent = true\n\n[proxy]\nport = {proxy}\nroutes = {{ \"/\" = {web} }}\n"
            ),
        ),
    ]);
    let mut child = axle_command(
        env!("CARGO_BIN_EXE_axle"),
        dir.path(),
        &["run", "dev", "--ui", "stream"],
    )
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .expect("axle starts");
    let mut lines = BufReader::new(child.stdout.take().expect("the output"))
        .lines()
        .map_while(Result::ok);
    let shown = lines
        .find(|line| line.starts_with("The proxy at"))
        .expect("Axle says where the proxy is");
    assert_eq!(
        shown,
        format!("The proxy at http://localhost:{proxy} sends / to localhost:{web}.")
    );
    let deadline = Instant::now() + Duration::from_secs(30);
    let answer = loop {
        let answer = get(proxy, "/products?page=2").unwrap_or_default();
        if answer.starts_with("HTTP/1.1 200") || Instant::now() > deadline {
            break answer;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let _ = child.kill();
    let _ = child.wait();
    assert!(
        answer.ends_with(&format!("web /products?page=2 localhost:{proxy}")),
        "{answer}"
    );
}

#[test]
fn warns_when_the_proxy_cannot_start() {
    let taken = TcpListener::bind("127.0.0.1:0").expect("a port is free");
    let port = taken.local_addr().expect("an address").port();
    for (proxy, expected) in [
        (
            "routes = { \"/\" = 5173 }".to_owned(),
            "the [proxy] section of axle.toml has routes but no port".to_owned(),
        ),
        (
            format!("port = {port}\nroutes = {{ \"/\" = 5173 }}"),
            format!("Axle couldn't start the proxy on port {port}"),
        ),
    ] {
        let dir = git_repo(&[
            (
                "package.json",
                r#"{ "name": "web", "scripts": { "dev": "node -e \"\"" }, "packageManager": "npm@11.0.0" }"#,
            ),
            (
                "axle.toml",
                &format!("[tasks.dev]\npersistent = true\n\n[proxy]\n{proxy}\n"),
            ),
        ]);
        let output = axle!(dir.path(), &["run", "dev", "--ui", "stream"]);
        assert!(stderr(&output).contains(&expected), "{}", stderr(&output));
        assert!(
            !stdout(&output).contains("The proxy at"),
            "{}",
            stdout(&output)
        );
    }
}

#[test]
fn refuses_a_route_that_is_not_a_path() {
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "web", "scripts": { "dev": "node -e \"\"" } }"#,
        ),
        (
            "axle.toml",
            "[proxy]\nport = 3000\nroutes = { \"api\" = 4000 }\n",
        ),
    ]);
    let output = axle!(dir.path(), &["run", "dev"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("a route has to be a path that starts with /"),
        "{}",
        stderr(&output)
    );
}
