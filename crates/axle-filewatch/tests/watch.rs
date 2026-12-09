use std::fs;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use axle_filewatch::{Changes, watch};
use axle_test_utils::repo;

const PATIENCE: Duration = Duration::from_secs(10);

fn next(changes: &Receiver<Changes>) -> Option<Changes> {
    changes.recv_timeout(PATIENCE).ok()
}

fn settle(changes: &Receiver<Changes>) {
    let started = Instant::now();
    while changes.recv_timeout(Duration::from_millis(300)).is_ok() && started.elapsed() < PATIENCE {
    }
}

#[test]
fn reports_a_burst_of_changes_once() {
    let dir = repo(&[("packages/a/index.js", "1"), ("packages/b/index.js", "1")]);
    let (_watcher, changes) = watch(dir.path(), &[]).expect("watches");
    settle(&changes);
    fs::write(dir.path().join("packages/a/index.js"), "2").expect("writes");
    fs::write(dir.path().join("packages/b/index.js"), "2").expect("writes");
    fs::write(dir.path().join("packages/b/new.js"), "1").expect("writes");
    let batch = next(&changes).expect("a batch of changes");
    assert_eq!(
        batch.files,
        [
            "packages/a/index.js",
            "packages/b/index.js",
            "packages/b/new.js"
        ]
    );
}

#[test]
fn reports_renamed_and_deleted_files() {
    let dir = repo(&[("a.js", "1"), ("b.js", "1")]);
    let (_watcher, changes) = watch(dir.path(), &[]).expect("watches");
    settle(&changes);
    fs::rename(dir.path().join("a.js"), dir.path().join("c.js")).expect("renames");
    fs::remove_file(dir.path().join("b.js")).expect("deletes");
    let batch = next(&changes).expect("a batch of changes");
    assert_eq!(batch.files, ["a.js", "b.js", "c.js"]);
}

#[test]
fn leaves_out_what_git_and_the_watch_settings_ignore() {
    let dir = repo(&[
        (".gitignore", "dist/\n*.log\n!keep.log\n"),
        ("docs/.gitignore", "drafts/\n"),
        ("src/index.js", "1"),
    ]);
    let (_watcher, changes) = watch(dir.path(), &["notes/**".to_owned()]).expect("watches");
    settle(&changes);
    for (path, text) in [
        ("dist/index.js", "1"),
        ("debug.log", "1"),
        ("docs/drafts/a.md", "1"),
        ("notes/a.md", "1"),
        ("node_modules/x/index.js", "1"),
        (".axle/cache/entry", "1"),
        ("keep.log", "1"),
        ("src/index.js", "2"),
    ] {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folder");
        fs::write(path, text).expect("writes");
    }
    let mut seen = Vec::new();
    while let Some(batch) = next(&changes) {
        seen.extend(batch.files);
        if seen.contains(&"src/index.js".to_owned()) && seen.contains(&"keep.log".to_owned()) {
            break;
        }
    }
    assert_eq!(seen, ["keep.log", "src/index.js"]);
}

#[test]
fn reads_the_ignore_rules_again_when_they_change() {
    let dir = repo(&[(".git/info/exclude", ""), ("src/index.js", "1")]);
    let (_watcher, changes) = watch(dir.path(), &[]).expect("watches");
    settle(&changes);
    fs::write(dir.path().join(".git/info/exclude"), "scratch/\n").expect("writes");
    settle(&changes);
    fs::create_dir_all(dir.path().join("scratch")).expect("makes the folder");
    fs::write(dir.path().join("scratch/a.js"), "1").expect("writes");
    fs::write(dir.path().join("src/index.js"), "2").expect("writes");
    let mut seen = Vec::new();
    while let Some(batch) = next(&changes) {
        seen.extend(batch.files);
        if seen.contains(&"src/index.js".to_owned()) {
            break;
        }
    }
    assert_eq!(seen, ["src/index.js"]);
}

#[test]
fn refuses_a_broken_pattern() {
    let dir = repo(&[("a.js", "1")]);
    let error = watch(dir.path(), &["[".to_owned()]).expect_err("the pattern is broken");
    assert_eq!(error.code(), "file-has-a-mistake");
}

#[test]
fn reports_changes_while_a_file_keeps_changing() {
    let dir = repo(&[("packages/a/index.js", "1"), ("log.txt", "")]);
    let (_watcher, changes) = watch(dir.path(), &[]).expect("watches");
    settle(&changes);
    let busy = dir.path().join("log.txt");
    let writer = std::thread::spawn(move || {
        let started = Instant::now();
        let mut count = 0;
        while started.elapsed() < Duration::from_secs(4) {
            count += 1;
            let _ = fs::write(&busy, count.to_string());
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    std::thread::sleep(Duration::from_millis(200));
    fs::write(dir.path().join("packages/a/index.js"), "2").expect("writes");
    let started = Instant::now();
    let mut seen = false;
    while !seen && started.elapsed() < Duration::from_secs(3) {
        let Ok(batch) = changes.recv_timeout(Duration::from_secs(3)) else {
            break;
        };
        seen = batch.files.iter().any(|file| file == "packages/a/index.js");
    }
    writer.join().expect("the writer stops");
    assert!(seen, "the change came in time");
}
