use std::fs;
use std::path::Path;

use axle_test_utils::{TempDir, axle, read, repo, stderr, stdout};

const COMPOSITE: &str = "{\n  \"compilerOptions\": { \"composite\": true }\n}\n";

fn repository(settings: &str) -> TempDir {
    repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        ("axle.toml", settings),
        ("packages/util/package.json", r#"{ "name": "util" }"#),
        ("packages/util/tsconfig.json", COMPOSITE),
        (
            "packages/ui/package.json",
            r#"{ "name": "ui", "dependencies": { "util": "*" } }"#,
        ),
        ("packages/ui/tsconfig.json", COMPOSITE),
        (
            "packages/docs/package.json",
            r#"{ "name": "docs", "dependencies": { "ui": "*" } }"#,
        ),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "dependencies": { "ui": "*", "docs": "*" } }"#,
        ),
        (
            "packages/web/tsconfig.json",
            "{\n  // Shared settings stay\n  \"compilerOptions\": { \"composite\": true },\n  \"references\": [\n    { \"path\": \"./tsconfig.node.json\" },\n    { \"path\": \"../util\" }\n  ]\n}\n",
        ),
        (
            "tsconfig.json",
            "{\n  \"files\": [],\n  \"references\": []\n}\n",
        ),
    ])
}

fn references(dir: &Path, file: &str) -> Vec<String> {
    let text = read(dir, file);
    text.split("\"path\": \"")
        .skip(1)
        .filter_map(|rest| rest.split_once('"'))
        .map(|(path, _)| path.to_owned())
        .collect()
}

#[test]
fn sets_each_packages_references_and_keeps_the_rest() {
    let dir = repository("[sync]\ntypescriptReferences = true\n");
    let output = axle!(dir.path(), &["sync", "--check"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("these files are out of date: packages/ui/tsconfig.json, packages/web/tsconfig.json, tsconfig.json"),
        "{}",
        stderr(&output)
    );

    let output = axle!(dir.path(), &["sync", "--dry-run"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("+++ b/packages/ui/tsconfig.json"),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        references(dir.path(), "packages/ui/tsconfig.json"),
        Vec::<String>::new()
    );

    let output = axle!(dir.path(), &["sync"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Updated packages/ui/tsconfig.json\nUpdated packages/web/tsconfig.json\nUpdated tsconfig.json\n"
    );
    assert_eq!(
        references(dir.path(), "packages/ui/tsconfig.json"),
        ["../util"]
    );
    assert_eq!(
        references(dir.path(), "packages/web/tsconfig.json"),
        ["./tsconfig.node.json", "../ui"]
    );
    let web = read(dir.path(), "packages/web/tsconfig.json");
    assert!(web.contains("// Shared settings stay"));
    assert!(
        web.contains(
            "    { \"path\": \"./tsconfig.node.json\" },\n    { \"path\": \"../ui\" }\n  ]"
        ),
        "{web}"
    );
    assert_eq!(
        references(dir.path(), "tsconfig.json"),
        ["./packages/ui", "./packages/util", "./packages/web"]
    );
    assert_eq!(read(dir.path(), "packages/util/tsconfig.json"), COMPOSITE);

    let output = axle!(dir.path(), &["sync", "--check"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "Nothing to change.\n");
}

#[test]
fn does_nothing_until_it_is_turned_on() {
    let dir = repository("");
    let output = axle!(dir.path(), &["sync", "--check"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).starts_with("Nothing to sync"),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        references(dir.path(), "packages/ui/tsconfig.json"),
        Vec::<String>::new()
    );
}

#[test]
fn refuses_a_tsconfig_it_cannot_read() {
    let dir = repository("[sync]\ntypescriptReferences = true\n");
    fs::write(
        dir.path().join("packages/ui/tsconfig.json"),
        "{ \"references\": {} }",
    )
    .expect("the file");
    let output = axle!(dir.path(), &["sync"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output)
            .contains("packages/ui/tsconfig.json has a mistake: references must be a list"),
        "{}",
        stderr(&output)
    );
    assert_eq!(
        references(dir.path(), "packages/web/tsconfig.json"),
        ["./tsconfig.node.json", "../util"]
    );
}

#[test]
fn leaves_a_file_without_a_last_newline_alone() {
    let dir = repository("[sync]\ntypescriptReferences = true\n");
    let output = axle!(dir.path(), &["sync"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let file = dir.path().join("packages/ui/tsconfig.json");
    let text = read(dir.path(), "packages/ui/tsconfig.json");
    fs::write(&file, text.trim_end()).expect("the file");
    let output = axle!(dir.path(), &["sync", "--check"]);
    assert!(output.status.success(), "{}", stderr(&output));
}
