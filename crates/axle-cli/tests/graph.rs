use std::path::{Path, PathBuf};
use std::process::Output;

use axle_test_utils::{axle_command, repo, stderr, stdout};
use serde_json::{Value, json};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/tasks")
}

fn graph(args: &[&str]) -> Output {
    axle_command(env!("CARGO_BIN_EXE_axle"), &fixture(), &["graph"])
        .args(args)
        .output()
        .expect("the axle binary runs")
}

fn shown(args: &[&str]) -> String {
    let output = graph(args);
    assert!(output.status.success(), "{}", stderr(&output));
    stdout(&output)
}

const PACKAGES: [&str; 4] = [
    "@fixture/core",
    "@fixture/left",
    "@fixture/right",
    "@fixture/web",
];

#[test]
fn prints_the_project_graph_without_task_names() {
    assert_eq!(
        shown(&[]),
        "@fixture/core\n@fixture/left uses @fixture/core\n@fixture/right uses @fixture/core\n@fixture/web uses @fixture/left, @fixture/right\n"
    );
    let listed: Value = serde_json::from_str(&shown(&["--format", "json"])).expect("JSON");
    assert_eq!(listed["formatVersion"], 1);
    assert_eq!(
        listed["projects"][3],
        json!({
            "name": "@fixture/web",
            "path": "packages/web",
            "kind": "package",
            "dependencies": ["@fixture/left", "@fixture/right"],
            "tags": [],
            "uses": [],
        })
    );
    assert_eq!(
        shown(&["--filter", "@fixture/web", "--format", "dot"]),
        "digraph projects {\n  \"@fixture/web\";\n}\n"
    );
}

#[test]
fn lists_each_project_s_tags_and_the_packages_it_uses_from_outside() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "dependencies": { "ui": "workspace:*", "react": "^19.0.0" }, "devDependencies": { "@acme/tokens": "^2.0.0" } }"#,
        ),
        ("packages/web/axle.toml", "tags = [\"type:app\"]\n"),
        ("packages/ui/package.json", r#"{ "name": "ui" }"#),
    ]);
    let output = axle_command(
        env!("CARGO_BIN_EXE_axle"),
        dir.path(),
        &["graph", "--format", "json"],
    )
    .output()
    .expect("the axle binary runs");
    let listed: Value = serde_json::from_str(&stdout(&output)).expect("JSON");
    assert_eq!(
        listed["projects"],
        json!([
            {
                "name": "ui",
                "path": "packages/ui",
                "kind": "package",
                "dependencies": [],
                "tags": [],
                "uses": [],
            },
            {
                "name": "web",
                "path": "packages/web",
                "kind": "package",
                "dependencies": ["ui"],
                "tags": ["type:app"],
                "uses": ["@acme/tokens", "react"],
            },
        ])
    );
}

#[test]
fn writes_a_self_contained_page_with_every_node() {
    let page = shown(&["build", "--format", "html"]);
    assert!(page.starts_with("<!doctype html>"), "{page}");
    for package in PACKAGES {
        assert!(
            page.contains(&format!("\"id\":\"{package}#build\"")),
            "{package}"
        );
    }
    assert!(
        !page.contains("/* DATA */")
            && !page.contains("/* SCRIPT */")
            && !page.contains("/* STYLE */")
    );
    assert!(
        !page
            .lines()
            .any(|line| line.starts_with("export ") || line.starts_with("import ")),
        "the page's script must not import or export"
    );
    assert!(!page.contains("src=") && !page.contains("href=\"http"));
}

#[test]
fn keeps_names_from_breaking_out_of_the_page() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (
            "packages/x/package.json",
            r#"{ "name": "</script><script>alert(1)</script>", "scripts": { "build": "echo" } }"#,
        ),
    ]);
    let output = axle_command(
        env!("CARGO_BIN_EXE_axle"),
        dir.path(),
        &["graph", "--format", "html"],
    )
    .output()
    .expect("the axle binary runs");
    assert!(output.status.success(), "{}", stderr(&output));
    let page = stdout(&output);
    assert!(!page.contains("<script>alert"), "{page}");
    assert!(page.contains("\\u003c/script\\u003e"), "{page}");

    let output = axle_command(
        env!("CARGO_BIN_EXE_axle"),
        dir.path(),
        &["graph", "--format", "svg"],
    )
    .output()
    .expect("the axle binary runs");
    let svg = stdout(&output);
    assert!(!svg.contains("<script"), "{svg}");
    assert!(svg.contains("&lt;/script&gt;"), "{svg}");
}

#[test]
fn draws_an_svg_with_a_box_for_each_node() {
    let svg = shown(&["build", "--format", "svg"]);
    assert!(
        svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""),
        "{svg}"
    );
    assert!(svg.trim_end().ends_with("</svg>"));
    assert_eq!(svg.matches("<rect ").count(), PACKAGES.len());
    assert_eq!(svg.matches("class=\"edge\"").count(), 4);
    for package in PACKAGES {
        assert!(
            svg.contains(&format!(">{package}#build</text>")),
            "{package}"
        );
    }
}

#[test]
fn marks_affected_packages_in_pictures_and_leaves_out_the_rest_in_text() {
    let dir = axle_test_utils::git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        ("packages/a/package.json", r#"{ "name": "a" }"#),
        ("packages/b/package.json", r#"{ "name": "b" }"#),
    ]);
    axle_test_utils::write(dir.path(), &[("packages/a/index.js", "changed")]);
    let run = |args: &[&str]| {
        let output = axle_command(env!("CARGO_BIN_EXE_axle"), dir.path(), &["graph"])
            .args(args)
            .output()
            .expect("the axle binary runs");
        assert!(output.status.success(), "{}", stderr(&output));
        stdout(&output)
    };
    assert_eq!(run(&["--affected", "--base", "HEAD"]), "a\n");
    let svg = run(&["--affected", "--base", "HEAD", "--format", "svg"]);
    assert_eq!(svg.matches("<rect ").count(), 2, "{svg}");
    assert_eq!(svg.matches("class=\"node affected\"").count(), 1, "{svg}");
    let page = run(&["--affected", "--base", "HEAD", "--format", "html"]);
    let data: Value = page
        .split_once(r#"<script id="graph-data" type="application/json">"#)
        .and_then(|(_, rest)| rest.split_once("</script>"))
        .and_then(|(data, _)| serde_json::from_str(data).ok())
        .expect("the page holds the graph as JSON");
    assert_eq!(data["affected"], true);
    assert_eq!(data["nodes"][0]["affected"], true);
    assert_eq!(data["nodes"][1]["affected"], false);
}

#[test]
fn keeps_unaffected_tasks_in_pictures_and_marks_each_affected_task() {
    let dir = axle_test_utils::git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (
            "packages/a/package.json",
            r#"{ "name": "a", "scripts": { "build": "echo" } }"#,
        ),
        (
            "packages/b/package.json",
            r#"{ "name": "b", "scripts": { "build": "echo" } }"#,
        ),
        (
            "packages/c/package.json",
            r#"{ "name": "c", "dependencies": { "b": "*" }, "scripts": { "build": "echo" } }"#,
        ),
    ]);
    axle_test_utils::write(
        dir.path(),
        &[
            ("packages/a/index.js", "changed"),
            ("packages/c/index.js", "changed"),
        ],
    );
    let run = |args: &[&str]| {
        let output = axle_command(env!("CARGO_BIN_EXE_axle"), dir.path(), &["graph", "build"])
            .args(args)
            .output()
            .expect("the axle binary runs");
        assert!(output.status.success(), "{}", stderr(&output));
        stdout(&output)
    };
    assert_eq!(
        run(&["--affected", "--base", "HEAD"]),
        "a#build\nb#build\nc#build after b#build\n"
    );
    let svg = run(&["--affected", "--base", "HEAD", "--format", "svg"]);
    assert_eq!(svg.matches("<rect ").count(), 3, "{svg}");
    let marks: Vec<&str> = svg
        .split("<g class=\"")
        .skip(1)
        .filter_map(|node| node.split_once('"'))
        .map(|(class, _)| class)
        .filter(|class| class.starts_with("node"))
        .collect();
    assert_eq!(marks, ["node affected", "node", "node affected"], "{svg}");
}

#[test]
fn writes_to_a_file_and_refuses_web_with_a_format() {
    let dir = repo(&[]);
    let file = dir.path().join("graph.svg");
    let output = graph(&["--format", "svg", "--output", &file.display().to_string()]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).starts_with("Wrote the graph to"));
    assert!(
        std::fs::read_to_string(&file)
            .expect("the file is written")
            .contains("@fixture/web")
    );

    let output = graph(&["--web", "--format", "svg"]);
    assert!(!output.status.success());

    let missing = dir.path().join("no/such/folder/graph.svg");
    let output = graph(&["--output", &missing.display().to_string()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("couldn't write the graph"),
        "{}",
        stderr(&output)
    );
}
