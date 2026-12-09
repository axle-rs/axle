use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use axle_test_utils::{TempDir, axle, copy, repo, stderr, stdout};
use serde_json::Value;

const SCHEMA: &str = "#:schema ./node_modules/@axle-rs/axle/axle.schema.json\n";

fn fixture(name: &str) -> TempDir {
    let dir = repo(&[]);
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures")
            .join(name),
        dir.path(),
    );
    dir
}

fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap_or_default()
}

fn plan(dir: &Path, tasks: &[&str]) -> BTreeSet<(String, Vec<String>)> {
    let mut args = vec!["run"];
    args.extend_from_slice(tasks);
    args.push("--dry=json");
    let output = axle!(dir, &args);
    let report: Value = serde_json::from_str(&stdout(&output))
        .unwrap_or_else(|_| panic!("a plan: {}", stderr(&output)));
    report["tasks"]
        .as_array()
        .expect("a list of tasks")
        .iter()
        .map(|task| {
            let waits = task["waitsFor"]
                .as_array()
                .expect("a list")
                .iter()
                .filter_map(|other| other.as_str().map(ToOwned::to_owned))
                .collect();
            (task["task"].as_str().unwrap_or_default().to_owned(), waits)
        })
        .collect()
}

#[test]
fn adds_axle_without_changing_what_runs() {
    for manager in ["npm", "pnpm", "yarn", "bun"] {
        let dir = fixture(manager);
        let before = plan(dir.path(), &["build", "test"]);
        let output = axle!(dir.path(), &["init"]);
        assert!(output.status.success(), "{manager}: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("Created axle.toml"), "{manager}: {text}");
        assert!(
            text.contains(&format!("Next, run {manager} install to install Axle.")),
            "{manager}: {text}"
        );
        assert_eq!(read(dir.path(), "axle.toml"), SCHEMA, "{manager}");
        let package: Value =
            serde_json::from_str(&read(dir.path(), "package.json")).expect("valid JSON");
        assert!(
            package["devDependencies"]["@axle-rs/axle"].is_string(),
            "{manager}: {package}"
        );
        assert!(
            read(dir.path(), ".gitignore")
                .lines()
                .any(|line| line == ".axle/")
        );
        assert_eq!(plan(dir.path(), &["build", "test"]), before, "{manager}");
    }
}

#[test]
fn keeps_what_is_already_there() {
    let dir = repo(&[
        (
            "package.json",
            "{\r\n  \"name\": \"root\",\r\n  \"devDependencies\": { \"@axle-rs/axle\": \"^9.0.0\" }\r\n}\r\n",
        ),
        (".gitignore", "node_modules\r\n/.axle\r\n"),
    ]);
    let output = axle!(dir.path(), &["init"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(!text.contains("package.json"), "{text}");
    assert!(!text.contains("install"), "{text}");
    assert_eq!(read(dir.path(), ".gitignore"), "node_modules\r\n/.axle\r\n");
}

#[test]
fn adds_to_a_gitignore_in_its_own_line_endings() {
    let dir = repo(&[
        ("package.json", r#"{ "name": "root" }"#),
        (".gitignore", "node_modules\r\ndist"),
    ]);
    let output = axle!(dir.path(), &["init"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        read(dir.path(), ".gitignore"),
        "node_modules\r\ndist\r\n.axle/\r\n"
    );
}

#[test]
fn replaces_an_axle_toml_only_with_force() {
    let dir = repo(&[
        ("package.json", r#"{ "name": "root" }"#),
        ("axle.toml", "[tasks.build]\nnot valid = \n"),
    ]);
    let refused = axle!(dir.path(), &["init"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        stderr(&refused).contains("axle.toml already exists"),
        "{}",
        stderr(&refused)
    );
    assert!(stderr(&refused).contains("axle init --force"));
    assert_eq!(
        read(dir.path(), "axle.toml"),
        "[tasks.build]\nnot valid = \n"
    );
    assert_eq!(read(dir.path(), ".gitignore"), "");
    let forced = axle!(dir.path(), &["init", "--force"]);
    assert!(forced.status.success(), "{}", stderr(&forced));
    assert!(stdout(&forced).contains("Updated axle.toml"));
    assert_eq!(read(dir.path(), "axle.toml"), SCHEMA);
}

#[test]
fn shows_the_changes_and_writes_nothing_with_dry_run() {
    let dir = repo(&[(
        "package.json",
        "{\n  \"name\": \"root\",\n  \"devDependencies\": {}\n}\n",
    )]);
    let output = axle!(dir.path(), &["init", "--dry-run"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("--- /dev/null\n+++ b/axle.toml\n"), "{text}");
    assert!(text.contains("+#:schema ./node_modules/@axle-rs/axle/axle.schema.json\n"));
    assert!(
        text.contains("--- a/package.json\n+++ b/package.json\n"),
        "{text}"
    );
    assert!(
        text.ends_with("+.axle/\n\nNothing was written, because of --dry-run.\n"),
        "{text}"
    );
    assert!(!dir.path().join("axle.toml").exists());
    assert!(!dir.path().join(".gitignore").exists());
    assert_eq!(
        read(dir.path(), "package.json"),
        "{\n  \"name\": \"root\",\n  \"devDependencies\": {}\n}\n"
    );
}
