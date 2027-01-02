#![cfg(target_os = "linux")]

use std::sync::{Arc, Mutex, PoisonError};

use axle_test_utils::{
    FakeCollector, TempDir, axle_command, events, git_repo, named, repo, stderr, stdout, write,
};
use serde_json::{Value, json};

const TASK: &str = "app#build";
const READ: &str = "packages/app/src/a.txt";
const UNREAD: &str = "packages/app/src/b.txt";

fn app() -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "made.txt\n.axle/\n"),
        ("packages/app/package.json", r#"{ "name": "app" }"#),
        (READ, "a\n"),
        (UNREAD, "b\n"),
        (
            "packages/app/axle.toml",
            "[tasks.build]\ncommand = \"cat src/a.txt > made.txt\"\noutputs = [\"made.txt\"]\n",
        ),
    ])
}

struct Cloud {
    server: FakeCollector,
    kept: Arc<Mutex<Value>>,
    cache: TempDir,
}

impl Cloud {
    fn start() -> Self {
        let kept = Arc::new(Mutex::new(json!({})));
        let held = Arc::clone(&kept);
        let server = FakeCollector::routed(move |request| {
            let path = request.path.as_str();
            let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
            if path.starts_with("/v1/footprints/wanted") {
                return ("200 OK", json!({ "footprints": *held }).to_string());
            }
            if path.starts_with("/v1/footprints") {
                *held = request.body["footprints"].clone();
                return ("200 OK", "{}".to_owned());
            }
            if request.method == "PUT" {
                return ("200 OK", "{}".to_owned());
            }
            ("404 Not Found", "{}".to_owned())
        });
        Self {
            server,
            kept,
            cache: repo(&[]),
        }
    }

    fn footprint(&self) -> Value {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)[TASK].clone()
    }

    fn run(&self, dir: &TempDir) -> Vec<Value> {
        let mut command = axle_command(
            env!("CARGO_BIN_EXE_axle"),
            dir.path(),
            &["run", "build", "--json"],
        );
        let output = command
            .env("CI", "true")
            .env("AXLE_CACHE", "local:rw")
            .env("AXLE_CACHE_DIR", self.cache.path())
            .env("AXLE_REMOTE_CACHE_URL", &self.server.endpoint)
            .output()
            .expect("the axle binary runs");
        assert!(output.status.success(), "{}", stderr(&output));
        events(&stdout(&output))
    }
}

fn names(list: &Value) -> Vec<&str> {
    list.as_array()
        .map(|files| files.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

#[test]
fn a_task_is_hashed_from_the_files_it_read_on_an_earlier_run() {
    let cloud = Cloud::start();
    let dir = app();
    let first = cloud.run(&dir);
    assert_eq!(named(&first, "cache-stored").len(), 1, "{first:?}");
    let footprint = cloud.footprint();
    assert_eq!(names(&footprint["read"]), [READ], "{footprint}");
    assert!(names(&footprint["known"]).contains(&UNREAD), "{footprint}");

    let second = cloud.run(&dir);
    assert!(named(&second, "cache-hit").is_empty(), "{second:?}");
    assert_eq!(named(&second, "cache-stored").len(), 1, "{second:?}");

    write(dir.path(), &[(UNREAD, "changed\n")]);
    let third = cloud.run(&dir);
    assert_eq!(named(&third, "cache-hit").len(), 1, "{third:?}");

    write(dir.path(), &[(READ, "changed\n")]);
    let fourth = cloud.run(&dir);
    assert!(named(&fourth, "cache-hit").is_empty(), "{fourth:?}");
}

#[test]
fn a_result_isnt_stored_when_the_task_read_past_its_footprint() {
    let cloud = Cloud::start();
    let dir = app();
    cloud.run(&dir);
    {
        let mut kept = cloud.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept[TASK]["read"] = json!([]);
    }
    let narrowed = cloud.run(&dir);
    assert!(named(&narrowed, "cache-hit").is_empty(), "{narrowed:?}");
    assert!(named(&narrowed, "cache-stored").is_empty(), "{narrowed:?}");
    assert_eq!(names(&cloud.footprint()["read"]), [READ]);
}

#[test]
fn a_server_without_footprints_changes_nothing() {
    let server = FakeCollector::routed(|request| {
        if request.method == "PUT" {
            return ("200 OK", "{}".to_owned());
        }
        ("404 Not Found", "{}".to_owned())
    });
    let cloud = Cloud {
        server,
        kept: Arc::new(Mutex::new(json!({}))),
        cache: repo(&[]),
    };
    let dir = app();
    let first = cloud.run(&dir);
    assert_eq!(named(&first, "cache-stored").len(), 1, "{first:?}");
    assert!(named(&first, "warning").is_empty(), "{first:?}");
    assert!(
        cloud
            .server
            .received()
            .iter()
            .all(|request| !request.path.starts_with("/v1/footprints?")),
    );
    let second = cloud.run(&dir);
    assert_eq!(named(&second, "cache-hit").len(), 1, "{second:?}");
}
