use axle_test_utils::{TempDir, axle, git_repo, printed, statuses, stderr, stdout};
use serde_json::Value;

const PRINT: &str = "console.log(['printed', ...process.argv.slice(2)].join(' '))\n";

fn repository(files: &[(&str, &str)]) -> TempDir {
    let mut all = vec![
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        ("print.js", PRINT),
        (
            "packages/api/package.json",
            r#"{ "name": "api", "scripts": { "build": "node ../../print.js api" } }"#,
        ),
    ];
    all.extend_from_slice(files);
    git_repo(&all)
}

fn service() -> [(&'static str, &'static str); 2] {
    [
        ("axle.toml", "projects = [\"services/*\"]\n"),
        (
            "services/worker/axle.toml",
            r#"name = "worker"
tags = ["backend", "go"]
implicitDependencies = ["api"]

[tasks.build]
command = "node ../../print.js worker"
"#,
        ),
    ]
}

#[test]
fn runs_and_caches_a_project_in_any_language_after_what_it_depends_on() {
    let dir = repository(&service());
    let cache = dir.path().join(".axle/cache");
    let cache = cache.to_str().unwrap_or_default();
    let settings = [("AXLE_CACHE", "local:rw"), ("AXLE_CACHE_DIR", cache)];
    let first = axle!(dir.path(), &["run", "build", "--json"], &settings);
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    assert_eq!(printed(&first), ["printed api", "printed worker"]);
    let second = axle!(dir.path(), &["run", "build", "--json"], &settings);
    assert_eq!(
        statuses(&second),
        [
            ("api#build".to_owned(), "cached".to_owned()),
            ("worker#build".to_owned(), "cached".to_owned()),
        ]
    );
}

#[test]
fn selects_projects_by_tag() {
    let dir = repository(&service());
    let output = axle!(
        dir.path(),
        &["run", "build", "--filter", "tag:go", "--only", "--json"]
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(printed(&output), ["printed worker"]);
    let invalid = axle!(dir.path(), &["run", "build", "--filter", "tag:"]);
    assert_eq!(invalid.status.code(), Some(1));
    assert!(
        stderr(&invalid).contains("tag: needs the name of a tag"),
        "{}",
        stderr(&invalid)
    );
}

#[test]
fn lists_projects_with_their_kind_and_tags() {
    let dir = repository(&service());
    let listed: Value =
        serde_json::from_str(&stdout(&axle!(dir.path(), &["list", "--json"]))).expect("JSON");
    assert_eq!(
        listed["packages"][1],
        serde_json::json!({
            "name": "worker",
            "path": "services/worker",
            "kind": "project",
            "scripts": ["build"],
            "dependencies": ["api"],
            "tags": ["backend", "go"],
            "tasks": [{
                "name": "build",
                "command": "node ../../print.js worker",
                "description": null,
                "persistent": false,
                "interactive": false,
                "cache": true,
                "definedAt": { "file": "services/worker/axle.toml", "line": 6 }
            }]
        })
    );
    let text = stdout(&axle!(dir.path(), &["list"]));
    assert!(
        text.contains("Axle found 1 package and 1 project in "),
        "{text}"
    );
    assert!(
        text.contains(
            "worker (project)\n  Folder:      services/worker\n  Scripts:     build\n  Depends on:  api\n  Tags:        backend, go\n"
        ),
        "{text}"
    );
    let shown = stdout(&axle!(dir.path(), &["show", "worker"]));
    assert!(
        shown.starts_with("worker (services/worker), a project, tags backend and go\n"),
        "{shown}"
    );
}

#[test]
fn lists_each_task_with_what_it_runs_and_where_it_is_defined() {
    let dir = repository(&[
        ("axle.toml", "projects = [\"services/*\"]\n"),
        (
            "packages/web/package.json",
            "{\n  \"name\": \"web\",\n  \"scripts\": {\n    \"build\": \"vite build\",\n    \"dev\": \"vite\"\n  }\n}\n",
        ),
        ("packages/web/axle.toml", "[tasks.build]\ncache = false\n"),
        (
            "services/worker/axle.toml",
            "name = \"worker\"\n\n[tasks.serve]\ncommand = \"go run .\"\npersistent = true\ndescription = \"Starts the worker\"\n\n[tasks.login]\ncommand = \"node login.js\"\ninteractive = true\n",
        ),
    ]);
    let listed: Value =
        serde_json::from_str(&stdout(&axle!(dir.path(), &["list", "--json"]))).expect("JSON");
    let tasks = |name: &str| {
        listed["packages"]
            .as_array()
            .expect("packages")
            .iter()
            .find(|package| package["name"] == name)
            .map(|package| package["tasks"].clone())
            .expect("the package is listed")
    };
    let task = |name: &str, command: &str, flags: [bool; 3], file: &str, line: usize| {
        serde_json::json!({
            "name": name,
            "command": command,
            "description": null,
            "persistent": flags[0],
            "interactive": flags[1],
            "cache": flags[2],
            "definedAt": { "file": file, "line": line }
        })
    };
    let web = "packages/web/package.json";
    let worker = "services/worker/axle.toml";
    assert_eq!(
        tasks("web"),
        serde_json::json!([
            task("build", "vite build", [false, false, false], web, 4),
            task("dev", "vite", [true, false, true], web, 5),
        ])
    );
    let mut serve = task("serve", "go run .", [true, false, true], worker, 4);
    serve["description"] = "Starts the worker".into();
    assert_eq!(
        tasks("worker"),
        serde_json::json!([
            task("login", "node login.js", [false, true, false], worker, 9),
            serve,
        ])
    );
}

#[test]
fn removes_a_dependency_with_an_exclamation_mark() {
    let dir = repository(&[
        (
            "packages/web/package.json",
            r#"{ "name": "web", "dependencies": { "api": "*" }, "scripts": { "build": "node ../../print.js web" } }"#,
        ),
        (
            "packages/web/axle.toml",
            "implicitDependencies = [\"!api\"]\n",
        ),
    ]);
    let listed: Value =
        serde_json::from_str(&stdout(&axle!(dir.path(), &["list", "--json"]))).expect("JSON");
    assert_eq!(listed["packages"][1]["dependencies"], serde_json::json!([]));
}

#[test]
fn explains_each_mistake_in_a_project() {
    let cases: [(&str, &str, &str); 4] = [
        (
            "[tasks.build]\ncommand = \"go build\"\n",
            "error: services/worker/axle.toml has a mistake: a project listed under projects in axle.toml needs a name\n",
            "hint: Fix that line of services/worker/axle.toml, then run axle again.\n",
        ),
        (
            "name = \"worker\"\n\n[tasks.build]\noutputs = [\"bin/**\"]\n",
            "error: services/worker/axle.toml has a mistake: the task build has no command, and a project's tasks need one\n",
            "hint: Fix that line of services/worker/axle.toml, then run axle again.\n",
        ),
        (
            "name = \"api\"\n",
            "error: two projects are both named api: packages/api/package.json and services/worker/axle.toml\n",
            "hint: Rename one of the two so every name is unique.\n",
        ),
        (
            "name = \"worker\"\nimplicitDependencies = [\"apu\"]\n",
            "error: implicitDependencies in services/worker/axle.toml:2 names apu, which isn't a package or project in this repository\n",
            "hint: Did you mean api?\n",
        ),
    ];
    for (file, error, hint) in cases {
        let dir = repository(&[
            ("axle.toml", "projects = [\"services/*\"]\n"),
            ("services/worker/axle.toml", file),
        ]);
        let output = axle!(dir.path(), &["list"]);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(stderr(&output), format!("{error}{hint}"));
    }
}

#[test]
fn warns_about_a_pattern_that_finds_no_project() {
    let dir = repository(&[("axle.toml", "projects = [\"tools/*\"]\n")]);
    let output = axle!(dir.path(), &["list"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stderr(&output),
        "warning: the pattern \"tools/*\" under projects in axle.toml doesn't match any folder with an axle.toml, so it adds no projects\n\
         hint: Fix or remove the pattern, or add an axle.toml with a name to the folder.\n"
    );
}
