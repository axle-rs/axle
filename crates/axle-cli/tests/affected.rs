use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use axle_test_utils::{TempDir, axle, commit, copy, git, git_repo, stderr, stdout, write};
use serde_json::{Value, json};

const BUILD: &str = "const fs = require('fs');
const manifest = require(process.cwd() + '/package.json');
let out = fs.readFileSync('src.txt', 'utf8');
for (const name of Object.keys(manifest.dependencies || {})) {
  out += fs.readFileSync('../' + name + '/out.txt', 'utf8');
}
fs.writeFileSync('out.txt', out);
";

fn json(output: &Output) -> Value {
    assert!(output.status.success(), "{}", stderr(output));
    serde_json::from_slice(&output.stdout).expect("the output is JSON")
}

fn member(name: &str, dependencies: &[&str]) -> String {
    let dependencies: Vec<String> = dependencies
        .iter()
        .map(|name| format!(r#""{name}": "1.0.0""#))
        .collect();
    format!(
        r#"{{ "name": "{name}", "version": "1.0.0", "scripts": {{ "build": "node ../../build.js" }}, "dependencies": {{ {} }} }}"#,
        dependencies.join(", ")
    )
}

fn monorepo() -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (
            "package-lock.json",
            r#"{ "lockfileVersion": 3, "packages": {} }"#,
        ),
        (".gitignore", "out.txt\n"),
        ("build.js", BUILD),
        ("packages/core/package.json", &member("core", &[])),
        ("packages/core/src.txt", "core\n"),
        ("packages/ui/package.json", &member("ui", &["core"])),
        ("packages/ui/src.txt", "ui\n"),
        ("packages/web/package.json", &member("web", &["ui"])),
        ("packages/web/src.txt", "web\n"),
        ("packages/docs/package.json", &member("docs", &[])),
        ("packages/docs/src.txt", "docs\n"),
    ])
}

fn listed(report: &Value) -> Vec<(String, String)> {
    report["packages"]
        .as_array()
        .expect("a list of packages")
        .iter()
        .map(|package| {
            (
                package["name"].as_str().unwrap_or_default().to_owned(),
                package["reason"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(name, reason)| ((*name).to_owned(), (*reason).to_owned()))
        .collect()
}

#[test]
fn lists_the_changed_packages_and_their_dependents() {
    let dir = monorepo();
    write(dir.path(), &[("packages/ui/src.txt", "ui 2\n")]);
    let report = json(&axle!(dir.path(), &["affected", "--json"]));
    assert_eq!(report["base"], "main");
    assert_eq!(report["head"], Value::Null);
    assert_eq!(
        listed(&report),
        pairs(&[("ui", "changed"), ("web", "dependent")])
    );
    assert_eq!(report["packages"][1]["through"], "ui");
    let text = axle!(dir.path(), &["affected"]);
    assert_eq!(
        stdout(&text),
        "Comparing with main: 1 file changed in 1 package, which 1 other depends on.\n\nui   changed\nweb  depends on ui\n"
    );
}

#[test]
fn exits_with_1_when_a_package_it_watches_is_affected() {
    let dir = monorepo();
    let code = |args: &[&str]| {
        let mut all = vec!["affected", "--exit-code"];
        all.extend_from_slice(args);
        axle!(dir.path(), &all).status.code()
    };
    assert_eq!(code(&[]), Some(0));
    write(dir.path(), &[("packages/ui/src.txt", "ui 2\n")]);
    assert_eq!(code(&[]), Some(1));
    assert_eq!(code(&["web"]), Some(1));
    assert_eq!(code(&["docs", "core"]), Some(0));
    assert_eq!(code(&["docs", "web"]), Some(1));
    let output = axle!(dir.path(), &["affected", "--exit-code", "nope"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("there is no package named nope"),
        "{}",
        stderr(&output)
    );
}
#[test]
fn compares_a_branch_with_where_it_started() {
    let dir = monorepo();
    let _ = git(dir.path(), &["switch", "--quiet", "-c", "feature"]);
    write(dir.path(), &[("packages/docs/src.txt", "docs 2\n")]);
    commit(dir.path(), "docs");
    let _ = git(dir.path(), &["switch", "--quiet", "main"]);
    write(dir.path(), &[("packages/core/src.txt", "core 2\n")]);
    commit(dir.path(), "core");
    let _ = git(dir.path(), &["switch", "--quiet", "feature"]);
    let report = json(&axle!(dir.path(), &["affected", "--json"]));
    assert_eq!(listed(&report), pairs(&[("docs", "changed")]));
    let head = json(&axle!(
        dir.path(),
        &["affected", "--json", "--head", "main", "--base", "feature"],
    ));
    assert_eq!(
        listed(&head),
        pairs(&[
            ("core", "changed"),
            ("ui", "dependent"),
            ("web", "dependent")
        ])
    );
    let variable = axle!(
        dir.path(),
        &["affected", "--json"],
        &[("AXLE_SCM_BASE", "HEAD")],
    );
    assert_eq!(listed(&json(&variable)), Vec::new());
}

#[test]
fn compares_with_the_base_set_in_axle_toml() {
    let dir = monorepo();
    let _ = git(dir.path(), &["switch", "--quiet", "-c", "develop"]);
    write(dir.path(), &[("axle.toml", "base = \"develop\"\n")]);
    commit(dir.path(), "base");
    let _ = git(dir.path(), &["switch", "--quiet", "-c", "feature"]);
    write(dir.path(), &[("packages/docs/src.txt", "docs 2\n")]);
    commit(dir.path(), "docs");
    let report = json(&axle!(dir.path(), &["affected", "--json"]));
    assert_eq!(listed(&report), pairs(&[("docs", "changed")]));
    let given = json(&axle!(
        dir.path(),
        &["affected", "--json", "--base", "main"]
    ));
    assert_eq!(listed(&given).len(), 4);
    write(dir.path(), &[("axle.toml", "base = \"trunk\"\n")]);
    let missing = axle!(dir.path(), &["affected"]);
    assert!(
        stderr(&missing).contains("no branch, tag or commit named trunk (from base in axle.toml)"),
        "{}",
        stderr(&missing)
    );
}

#[test]
fn counts_a_root_file_as_a_change_to_everything() {
    let dir = monorepo();
    write(dir.path(), &[("tsconfig.json", "{}")]);
    let report = json(&axle!(dir.path(), &["affected", "--json"]));
    assert_eq!(listed(&report).len(), 4);
    assert!(
        listed(&report)
            .iter()
            .all(|(_, reason)| reason == "everything")
    );
    write(dir.path(), &[("packages/web/out.txt", "ignored")]);
    let _ = git(dir.path(), &["clean", "--quiet", "-f", "tsconfig.json"]);
    assert_eq!(
        listed(&json(&axle!(dir.path(), &["affected", "--json"]))),
        Vec::new()
    );
}

#[test]
fn explains_why_a_package_is_affected() {
    let dir = monorepo();
    write(dir.path(), &[("packages/core/src.txt", "core 2\n")]);
    let output = axle!(dir.path(), &["why", "affected", "web"]);
    assert_eq!(
        stdout(&output),
        "web is affected because core changed, and web depends on it:\n\n  web → ui → core\n\nChanged in core:\n  packages/core/src.txt\n"
    );
    let output = axle!(dir.path(), &["why", "affected", "docs"]);
    assert_eq!(
        stdout(&output),
        "docs isn't affected: nothing in it, or in the packages it depends on, changed since main.\n"
    );
    let output = axle!(dir.path(), &["why", "affected", "webb"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("there is no package named webb"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("Did you mean web?"),
        "{}",
        stderr(&output)
    );
}

fn planned(output: &Output) -> Vec<String> {
    json(output)["tasks"]
        .as_array()
        .expect("a list of tasks")
        .iter()
        .map(|task| task["task"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn plans_only_the_affected_tasks() {
    let dir = monorepo();
    write(dir.path(), &[("packages/ui/src.txt", "ui 2\n")]);
    let dry = |args: &[&str]| {
        let mut all = vec!["run", "build", "--dry=json"];
        all.extend(args);
        planned(&axle!(dir.path(), &all))
    };
    assert_eq!(
        dry(&["--affected"]),
        ["core#build", "ui#build", "web#build"]
    );
    assert_eq!(dry(&["--affected", "--only"]), ["ui#build", "web#build"]);
    assert_eq!(dry(&["--filter", "[main]", "--only"]), ["ui#build"]);
    assert_eq!(
        dry(&["--filter", "...[main]", "--only"]),
        ["ui#build", "web#build"]
    );
    assert_eq!(dry(&["--filter", "[main]..."]), ["core#build", "ui#build"]);
    assert_eq!(
        dry(&["--filter", "!...[main]"]),
        ["core#build", "docs#build"]
    );
    let graph = axle!(dir.path(), &["graph", "build", "--affected"]);
    assert_eq!(
        stdout(&graph),
        "core#build\nui#build after core#build\nweb#build after ui#build\n"
    );
}

fn outputs(folder: &Path) -> Vec<String> {
    ["core", "ui", "web", "docs"]
        .iter()
        .map(|name| {
            fs::read_to_string(folder.join("packages").join(name).join("out.txt"))
                .unwrap_or_default()
        })
        .collect()
}

#[test]
fn building_only_what_is_affected_matches_building_everything() {
    let dir = monorepo();
    let built = axle!(dir.path(), &["run", "build"]);
    assert!(built.status.success(), "{}", stderr(&built));
    write(dir.path(), &[("packages/ui/src.txt", "ui 2\n")]);
    let affected = axle!(dir.path(), &["run", "build", "--affected", "--only"]);
    assert!(affected.status.success(), "{}", stderr(&affected));
    assert!(
        stdout(&affected).starts_with("Comparing with main: 1 file changed in 1 package, which 1 other depends on.\nRunning build in 2 packages"),
        "{}",
        stdout(&affected)
    );
    let partly = outputs(dir.path());
    let everything = axle!(dir.path(), &["run", "build"]);
    assert!(everything.status.success(), "{}", stderr(&everything));
    assert_eq!(partly, outputs(dir.path()));
    assert_eq!(partly[2], "web\nui 2\ncore\n");
}

#[test]
fn runs_nothing_when_nothing_is_affected() {
    let dir = monorepo();
    let output = axle!(dir.path(), &["run", "build", "--affected"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Comparing with main: nothing changed.\nNothing to run.\n"
    );
    assert_eq!(stderr(&output), "");
}

fn lockfiles(stage: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/lockfiles/npm")
        .join(stage)
}

#[test]
fn follows_a_lockfile_change_to_the_packages_it_reaches() {
    let dir = git_repo(&[]);
    copy(&lockfiles("before"), dir.path());
    commit(dir.path(), "before");
    copy(&lockfiles("after"), dir.path());
    let report = json(&axle!(dir.path(), &["affected", "--json"]));
    assert_eq!(
        listed(&report),
        pairs(&[("a", "lockfile"), ("c", "dependent")])
    );
    let output = axle!(dir.path(), &["why", "affected", "a"]);
    assert_eq!(
        stdout(&output),
        "a uses dependencies that changed in package-lock.json.\n"
    );
    write(dir.path(), &[("package-lock.json", "{ broken")]);
    let broken = axle!(dir.path(), &["affected", "--json"]);
    let report = json(&broken);
    assert_eq!(listed(&report).len(), 3);
    let warning = report["warnings"][0].as_str().unwrap_or_default();
    assert!(
        warning.starts_with("Axle couldn't read package-lock.json at the working tree, so every package counts as affected"),
        "{warning}"
    );
}

#[test]
fn reports_problems_with_git() {
    let dir = monorepo();
    let missing = axle!(dir.path(), &["affected", "--base", "nope"]);
    assert!(!missing.status.success());
    assert!(
        stderr(&missing).contains("there is no branch, tag or commit named nope (from --base)"),
        "{}",
        stderr(&missing)
    );
    let range = axle!(
        dir.path(),
        &["run", "build", "--filter", "[nope]", "--json"],
    );
    let error: Value = serde_json::from_str(stdout(&range).lines().next().unwrap_or_default())
        .expect("a JSON error");
    assert_eq!(
        error["message"],
        json!("there is no branch, tag or commit named nope (from --filter)")
    );
    let _ = git(dir.path(), &["branch", "--quiet", "-m", "main", "trunk"]);
    let none = axle!(dir.path(), &["affected"]);
    assert!(
        stderr(&none).contains("there is no main or master branch"),
        "{}",
        stderr(&none)
    );
    let no_git = axle!(dir.path(), &["affected"], &[("PATH", "")]);
    assert!(
        stderr(&no_git).contains("Git isn't installed"),
        "{}",
        stderr(&no_git)
    );
    fs::remove_dir_all(dir.path().join(".git")).expect("the history is removed");
    let outside = axle!(dir.path(), &["affected"]);
    assert!(
        stderr(&outside).contains("isn't inside a Git repository"),
        "{}",
        stderr(&outside)
    );
    let plain = axle!(dir.path(), &["run", "build", "--dry=json"]);
    assert!(plain.status.success(), "{}", stderr(&plain));
}

#[test]
fn skips_a_task_whose_inputs_leave_the_change_out() {
    let dir = monorepo();
    write(
        dir.path(),
        &[("axle.toml", "[tasks.build]\ninputs = [\"src.txt\"]\n")],
    );
    commit(dir.path(), "inputs");
    write(
        dir.path(),
        &[
            ("packages/ui/README.md", "# ui\n"),
            ("packages/docs/src.txt", "docs 2\n"),
        ],
    );
    let dry = || {
        planned(&axle!(
            dir.path(),
            &["run", "build", "--dry=json", "--affected"]
        ))
    };
    assert_eq!(dry(), ["docs#build"]);
    let why = |task: &str| stdout(&axle!(dir.path(), &["why", "affected", task]));
    assert_eq!(
        why("docs#build"),
        "docs#build is affected because packages/docs/src.txt changed, and its input \"src.txt\" matches it.\n"
    );
    assert_eq!(
        why("ui#build"),
        "ui#build isn't affected: nothing it reads changed since main, and no task it waits for is affected.\n"
    );
    write(dir.path(), &[("packages/core/src.txt", "core 2\n")]);
    assert_eq!(dry(), ["core#build", "docs#build", "ui#build", "web#build"]);
    assert_eq!(
        why("web#build"),
        "web#build is affected because it waits for core#build, which is affected:\n\n  web#build → ui#build → core#build\n\ncore#build is affected because packages/core/src.txt changed, and its input \"src.txt\" matches it.\n"
    );
}

#[test]
fn goes_back_to_project_level_affected() {
    let dir = monorepo();
    write(
        dir.path(),
        &[(
            "axle.toml",
            "affected = \"projects\"\n\n[tasks.build]\ninputs = [\"src.txt\"]\n",
        )],
    );
    commit(dir.path(), "inputs");
    write(dir.path(), &[("packages/ui/README.md", "# ui\n")]);
    assert_eq!(
        planned(&axle!(
            dir.path(),
            &["run", "build", "--dry=json", "--affected"]
        )),
        ["core#build", "ui#build", "web#build"]
    );
    assert_eq!(
        stdout(&axle!(dir.path(), &["why", "affected", "ui#build"])),
        "ui#build is affected whenever ui is, as axle.toml sets affected = \"projects\":\n\nui is affected because files in it changed.\n\nChanged in ui:\n  packages/ui/README.md\n"
    );
}

#[test]
fn asks_for_a_package_or_task_to_explain() {
    let dir = monorepo();
    let output = axle!(dir.path(), &["why", "affected"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "error: no package or task was named\nhint: Name a package or one package's task, such as axle why affected web or axle why affected web#build.\n"
    );
}
