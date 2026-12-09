use std::fs;

use axle_engine::edits::{Change, write};
use axle_test_utils::repo;

fn change(file: &str, before: Option<&str>, after: &str) -> Change {
    Change {
        file: file.to_owned(),
        before: before.map(ToOwned::to_owned),
        after: after.to_owned(),
    }
}

#[test]
fn shows_a_change_as_a_unified_diff() {
    assert_eq!(
        change("a.txt", Some("one\ntwo\n"), "one\nthree\n").diff(),
        "--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,2 @@\n one\n-two\n+three\n"
    );
    assert_eq!(
        change("new/b.txt", None, "hello\n").diff(),
        "--- /dev/null\n+++ b/new/b.txt\n@@ -0,0 +1 @@\n+hello\n"
    );
}

#[test]
fn writes_every_file_and_creates_their_folders() {
    let dir = repo(&[("a.txt", "old\n")]);
    write(
        dir.path(),
        &[
            change("a.txt", Some("old\n"), "new\n"),
            change("deep/b.txt", None, "made\n"),
        ],
    )
    .expect("both files are written");
    assert_eq!(
        fs::read_to_string(dir.path().join("a.txt")).ok().as_deref(),
        Some("new\n")
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("deep/b.txt"))
            .ok()
            .as_deref(),
        Some("made\n")
    );
}

#[test]
fn writes_nothing_when_one_file_cant_be_written() {
    let dir = repo(&[("a.txt", "old\n"), ("blocked", "a file, not a folder\n")]);
    let failed = write(
        dir.path(),
        &[
            change("a.txt", Some("old\n"), "new\n"),
            change("blocked/b.txt", None, "made\n"),
        ],
    )
    .expect_err("a folder can't be made where a file is");
    assert_eq!(failed.code, "file-not-written");
    assert!(
        failed.message.starts_with("couldn't write blocked/b.txt"),
        "{}",
        failed.message
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("a.txt")).ok().as_deref(),
        Some("old\n")
    );
    let mut left: Vec<String> = fs::read_dir(dir.path())
        .expect("the folder is readable")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["a.txt", "blocked"]);
}
