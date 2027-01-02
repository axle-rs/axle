use std::fs;
use std::path::Path;

use axle_cache::{Limits, Mode};
use axle_engine::caching::{self, Prepared, Settings};
use axle_engine::watching::{Chosen, Selection, narrow};
use axle_run::Status;
use axle_task_graph::{Plan, Request, TaskKind};
use axle_test_utils::{TempDir, git_repo, write};

const TOML: &str = r#"
[tasks.build]
outputs = ["dist/**"]

[tasks.bundle]
dependsOn = ["^build"]
inputs = ["default", "^outputs"]

[tasks.dev]
restart = true
"#;

fn fixture() -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "dist/\n"),
        ("axle.toml", TOML),
        (
            "packages/core/package.json",
            r#"{ "name": "core", "scripts": { "build": "b", "dev": "d" } }"#,
        ),
        ("packages/core/index.js", "core"),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "b", "bundle": "b", "dev": "d" }, "dependencies": { "core": "*" } }"#,
        ),
        ("packages/web/axle.toml", "[tasks.dev]\nrestart = false\n"),
        ("packages/web/index.js", "web"),
        (
            "packages/docs/package.json",
            r#"{ "name": "docs", "scripts": { "build": "b" } }"#,
        ),
        ("packages/docs/index.md", "docs"),
    ])
}

fn prepared(root: &Path) -> (Plan, Prepared) {
    let mut workspace = axle_repository::discover(root).expect("the repository is found");
    let config = axle_engine::repository::configure(
        &mut workspace,
        axle_engine::repository::Plugins::Required,
    )
    .expect("it is configured");
    let request = Request {
        tasks: vec!["build".to_owned(), "bundle".to_owned(), "dev".to_owned()],
        ..Request::default()
    };
    let plan = axle_task_graph::plan(&workspace, &config, &request).expect("a plan");
    let settings = Settings {
        mode: Mode {
            read: false,
            write: false,
        },
        strict: false,
        folder: None,
        limits: Limits::default(),
        remote: None,
        footprints: None,
    };
    let prepared = caching::prepare(&workspace, &config, &plan, &request, &[], &settings)
        .expect("the tasks are hashed");
    (plan, prepared)
}

fn build(root: &Path, package: &str, contents: &str) {
    write(
        root,
        &[(&format!("packages/{package}/dist/out.js"), contents)],
    );
}

fn pass_all(root: &Path, selection: &mut Selection) {
    for package in ["core", "web", "docs"] {
        build(root, package, package);
    }
    let (plan, mut prepared) = prepared(root);
    caching::settle_all(&mut prepared, root).expect("the hashes settle");
    for (task, planned) in plan.tasks.iter().zip(&prepared.tasks) {
        if task.kind == TaskKind::Script {
            selection.record(&task.id.to_string(), Status::Passed, planned.hash());
        }
    }
}

fn chosen(root: &Path, selection: &Selection, changed: &[&str]) -> (Vec<String>, Vec<String>) {
    let (plan, prepared) = prepared(root);
    let changed: Vec<String> = changed.iter().map(|&file| file.to_owned()).collect();
    let Chosen { tasks, restart } = selection
        .choose(&plan, &prepared, root, &changed)
        .expect("the tasks are chosen");
    let names = plan
        .tasks
        .iter()
        .zip(tasks)
        .filter(|(_, chosen)| *chosen)
        .map(|(task, _)| task.id.to_string())
        .collect();
    (names, restart)
}

#[test]
fn chooses_every_task_before_any_has_passed() {
    let dir = fixture();
    let (tasks, _) = chosen(dir.path(), &Selection::default(), &[]);
    assert_eq!(
        tasks,
        ["core#build", "docs#build", "web#build", "web#bundle"]
    );
}

#[test]
fn chooses_nothing_when_nothing_changed() {
    let dir = fixture();
    let mut selection = Selection::default();
    pass_all(dir.path(), &mut selection);
    assert_eq!(
        chosen(dir.path(), &selection, &[]),
        (Vec::new(), Vec::new())
    );
}

#[test]
fn a_change_reaches_the_tasks_that_depend_on_it() {
    let dir = fixture();
    let mut selection = Selection::default();
    pass_all(dir.path(), &mut selection);
    fs::write(dir.path().join("packages/core/index.js"), "changed").expect("an edit");
    let (tasks, restart) = chosen(dir.path(), &selection, &["packages/core/index.js"]);
    assert_eq!(tasks, ["core#build", "web#build", "web#bundle"]);
    assert_eq!(restart, ["core#dev"]);
}

#[test]
fn a_task_waiting_on_outputs_runs_for_its_own_files() {
    let dir = fixture();
    let mut selection = Selection::default();
    pass_all(dir.path(), &mut selection);
    fs::write(dir.path().join("packages/web/index.js"), "changed").expect("an edit");
    let (tasks, restart) = chosen(dir.path(), &selection, &["packages/web/index.js"]);
    assert_eq!(tasks, ["web#build", "web#bundle"]);
    assert_eq!(restart, Vec::<String>::new());
}

#[test]
fn a_task_waiting_on_outputs_runs_when_they_change() {
    let dir = fixture();
    let mut selection = Selection::default();
    pass_all(dir.path(), &mut selection);
    build(dir.path(), "core", "rebuilt");
    let (tasks, _) = chosen(dir.path(), &selection, &["packages/core/dist/out.js"]);
    assert_eq!(tasks, ["web#bundle"]);
}

#[test]
fn failed_and_stopped_tasks_run_again() {
    let dir = fixture();
    let mut selection = Selection::default();
    pass_all(dir.path(), &mut selection);
    selection.record("docs#build", Status::Failed, None);
    selection.record("core#build", Status::Stopped, None);
    let (tasks, restart) = chosen(dir.path(), &selection, &[]);
    assert_eq!(tasks, ["core#build", "docs#build", "web#bundle"]);
    assert_eq!(restart, Vec::<String>::new());
}

#[test]
fn narrows_the_plan_and_its_hashes_together() {
    let dir = fixture();
    let (plan, prepared) = prepared(dir.path());
    let kept: Vec<bool> = plan
        .tasks
        .iter()
        .map(|task| task.id.package == "web")
        .collect();
    let hashes: Vec<_> = plan
        .tasks
        .iter()
        .zip(&prepared.tasks)
        .filter(|(task, _)| task.id.package == "web")
        .map(|(_, planned)| planned.hash().cloned())
        .collect();
    let (plan, prepared) = narrow(plan, prepared, &kept);
    let names: Vec<String> = plan.tasks.iter().map(|task| task.id.to_string()).collect();
    assert_eq!(names, ["web#build", "web#bundle", "web#dev"]);
    assert_eq!(
        prepared
            .tasks
            .iter()
            .map(|planned| planned.hash().cloned())
            .collect::<Vec<_>>(),
        hashes
    );
    assert!(plan.tasks.iter().all(|task| task.waits_for.is_empty()));
}
