use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use axle_test_utils::{TempDir, axle_command, git_fixture, git_repo, repo};
use serde_json::Value;

const PATIENCE: Duration = Duration::from_secs(60);
const QUIET: Duration = Duration::from_secs(2);
const BUILD: &str = r#"{ "name": "NAME", "scripts": { "build": "node -e \"\"" }DEPENDS }"#;
const CHANGED: &str = r"const { AXLE_CHANGED_PACKAGES: packages, AXLE_CHANGED_FILES: files } = process.env;
console.log(packages === undefined ? 'first' : `${packages.split('\n')} ${files.split('\n')}`);
";

fn package(name: &str, depends: &str) -> String {
    BUILD.replace("NAME", name).replace("DEPENDS", depends)
}

fn fixture() -> TempDir {
    let core = package("core", "");
    let web = package("web", r#", "dependencies": { "core": "*" }"#);
    let docs = package("docs", "");
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "dist/\nnode_modules/\n.axle/\n"),
        ("axle.toml", "[watch]\nignore = [\"**/*.log\"]\n"),
        ("changed.mjs", CHANGED),
        ("packages/core/package.json", &core),
        ("packages/core/index.js", "core"),
        ("packages/web/package.json", &web),
        ("packages/web/index.js", "web"),
        ("packages/docs/package.json", &docs),
        ("packages/docs/index.md", "docs"),
    ])
}

struct Watching {
    child: Child,
    events: Receiver<Value>,
}

impl Watching {
    fn start(folder: &Path, args: &[&str]) -> Self {
        let mut child = axle_command(env!("CARGO_BIN_EXE_axle"), folder, args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("axle watch starts");
        let stdout = child.stdout.take().expect("its output is piped");
        let (sender, events) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let event = serde_json::from_str(&line).expect("each line is JSON");
                if sender.send(event).is_err() {
                    return;
                }
            }
        });
        Self { child, events }
    }

    fn run(&self) -> (Vec<String>, Vec<String>) {
        let deadline = Instant::now() + PATIENCE;
        let (mut files, mut started) = (Vec::new(), Vec::new());
        loop {
            let event = self
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("the run finishes in time");
            let text = |field: &str| event[field].as_str().unwrap_or_default().to_owned();
            match text("event").as_str() {
                "watch-change" => {
                    files = event["files"]
                        .as_array()
                        .expect("a list of files")
                        .iter()
                        .map(|file| file.as_str().unwrap_or_default().to_owned())
                        .collect();
                }
                "task-started" => started.push(text("task")),
                "run-finished" => return (files, started),
                _ => {}
            }
        }
    }

    fn lines(&self) -> Vec<(String, String)> {
        let mut lines = Vec::new();
        loop {
            let event = self
                .events
                .recv_timeout(PATIENCE)
                .expect("the run finishes in time");
            let text = |field: &str| event[field].as_str().unwrap_or_default().to_owned();
            match text("event").as_str() {
                "output" => lines.push((text("task"), text("line"))),
                "run-finished" => {
                    lines.sort();
                    return lines;
                }
                _ => {}
            }
        }
    }

    fn error(&self) -> String {
        loop {
            let event = self
                .events
                .recv_timeout(PATIENCE)
                .expect("the error comes in time");
            if event["event"] == "error" {
                return event["code"].as_str().unwrap_or_default().to_owned();
            }
        }
    }

    fn nothing(&self) {
        assert!(
            self.events.recv_timeout(QUIET).is_err(),
            "nothing should run"
        );
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn edit(folder: &Path, file: &str) {
    let path = folder.join(file);
    let before = fs::read_to_string(&path).unwrap_or_default();
    fs::create_dir_all(path.parent().expect("the file has a folder")).expect("a folder");
    fs::write(path, format!("{before}changed\n")).expect("the file is written");
}

#[test]
fn runs_again_only_what_a_change_affects() {
    let dir = fixture();
    let watching = Watching::start(dir.path(), &["watch", "build", "--json"]);
    let (_, first) = watching.run();
    assert_eq!(first, ["core#build", "docs#build", "web#build"]);

    edit(dir.path(), "packages/web/index.js");
    assert_eq!(
        watching.run(),
        (
            vec!["packages/web/index.js".to_owned()],
            vec!["web#build".to_owned()]
        )
    );

    edit(dir.path(), "packages/core/index.js");
    assert_eq!(
        watching.run(),
        (
            vec!["packages/core/index.js".to_owned()],
            vec!["core#build".to_owned(), "web#build".to_owned()]
        )
    );

    edit(dir.path(), "packages/docs/debug.log");
    edit(dir.path(), "packages/docs/dist/index.html");
    watching.nothing();
}

#[test]
fn reads_the_repository_again_when_it_changes() {
    let dir = fixture();
    let watching = Watching::start(dir.path(), &["watch", "build", "--json"]);
    let _ = watching.run();
    fs::write(
        dir.path().join("packages/docs/package.json"),
        package("docs", r#", "dependencies": { "core": "*" }"#),
    )
    .expect("docs now depends on core");
    let (_, started) = watching.run();
    assert_eq!(started, ["docs#build"]);
    edit(dir.path(), "packages/core/index.js");
    let (_, started) = watching.run();
    assert_eq!(started, ["core#build", "docs#build", "web#build"]);
}

#[test]
fn shows_a_mistake_and_keeps_watching_until_it_is_fixed() {
    let dir = fixture();
    let watching = Watching::start(dir.path(), &["watch", "build", "--json"]);
    let _ = watching.run();
    fs::write(dir.path().join("axle.toml"), "[watch\n").expect("a broken axle.toml");
    assert_eq!(watching.error(), "file-has-a-mistake");
    fs::write(dir.path().join("axle.toml"), "[watch]\n").expect("a fixed axle.toml");
    let (files, started) = watching.run();
    assert_eq!(files, ["axle.toml"]);
    assert_eq!(started, ["core#build", "docs#build", "web#build"]);
}

#[test]
fn runs_a_command_again_where_a_change_reaches_and_says_what_changed() {
    let dir = fixture();
    let watching = Watching::start(
        dir.path(),
        &[
            "exec",
            "--watch",
            "--json",
            "--",
            "node",
            "../../changed.mjs",
        ],
    );
    let line = |task: &str, text: &str| (task.to_owned(), text.to_owned());
    assert_eq!(
        watching.lines(),
        [
            line("core#exec", "first"),
            line("docs#exec", "first"),
            line("web#exec", "first")
        ]
    );
    edit(dir.path(), "packages/core/index.js");
    assert_eq!(
        watching.lines(),
        [
            line("core#exec", "core packages/core/index.js"),
            line("web#exec", "core packages/core/index.js")
        ]
    );
    edit(dir.path(), "packages/docs/index.md");
    assert_eq!(
        watching.lines(),
        [line("docs#exec", "docs packages/docs/index.md")]
    );
}

#[test]
fn writes_each_round_to_the_log_file() {
    let dir = fixture();
    let logs = repo(&[]);
    let log = logs.path().join("watch.log");
    let watching = Watching::start(
        dir.path(),
        &[
            "exec",
            "--watch",
            "--json",
            "--log-file",
            log.to_str().expect("a readable path"),
            "--",
            "node",
            "../../changed.mjs",
        ],
    );
    let _ = watching.lines();
    edit(dir.path(), "packages/docs/index.md");
    let _ = watching.lines();
    let deadline = Instant::now() + PATIENCE;
    let text = loop {
        let text = fs::read_to_string(&log).unwrap_or_default();
        if text.matches(" passed in ").count() == 2 || Instant::now() > deadline {
            break text;
        }
        thread::sleep(Duration::from_millis(50));
    };
    for expected in [
        "core#exec  first\n",
        "docs#exec  docs packages/docs/index.md\n",
        "\n3 tasks passed in ",
        "\n1 task passed in ",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
}

#[test]
fn passes_the_test_files_each_change_reaches() {
    let dir = git_fixture("test-impact");
    let watching = Watching::start(dir.path(), &["watch", "test", "--json"]);
    let printed = || {
        watching
            .lines()
            .into_iter()
            .filter(|(_, line)| line.starts_with('['))
            .map(|(task, line)| format!("{task} {line}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        printed(),
        [
            "@acme/docs#test []",
            "@acme/ui#test []",
            "@acme/web#test []"
        ]
    );
    edit(dir.path(), "packages/ui/src/card.ts");
    assert_eq!(
        printed(),
        [
            r#"@acme/ui#test ["src/card.test.ts"]"#,
            r#"@acme/web#test ["src/button.test.tsx"]"#
        ]
    );
}
