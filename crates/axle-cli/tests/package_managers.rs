use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use axle_test_utils::{
    TempDir, axle, commit, git, git_identity, git_repo, repo, stderr, stdout, write,
};
use serde_json::Value;

const BUILD: &str = r#"import fs from "node:fs";
fs.mkdirSync("dist/nested", { recursive: true });
fs.writeFileSync("dist/out.txt", "built a");
fs.writeFileSync("dist/nested/data.json", JSON.stringify({ a: [1, 2] }));
console.log("built a");
"#;

fn shell(dir: &Path, command: &str) -> Output {
    let shell = if cfg!(windows) {
        ["cmd", "/C"]
    } else {
        ["sh", "-c"]
    };
    Command::new(shell[0])
        .args([shell[1], command])
        .env("YARN_ENABLE_IMMUTABLE_INSTALLS", "false")
        .env("YARN_CACHE_FOLDER", dir.join(".yarn/cache"))
        .current_dir(dir)
        .output()
        .expect("the shell runs")
}

fn required(name: &str, reason: &str) {
    assert!(
        env::var_os("AXLE_TEST_PACKAGE_MANAGERS").is_none(),
        "{name} is missing or failed: {reason}"
    );
}

fn monorepo(lockfile: &str, workspaces: (&str, &str)) -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "dist\nnode_modules\n.yarn\n.pnp.*\n"),
        (lockfile, ""),
        workspaces,
        (
            "packages/a/package.json",
            r#"{ "name": "a", "version": "1.0.0", "scripts": { "arguments": "node show.mjs", "build": "node build.mjs" } }"#,
        ),
        (
            "packages/a/show.mjs",
            "console.log(JSON.stringify(process.argv.slice(2)))",
        ),
        ("packages/a/build.mjs", BUILD),
    ])
}

fn pnpm() -> TempDir {
    monorepo(
        "readme.md",
        ("pnpm-workspace.yaml", "packages:\n  - packages/*\n"),
    )
}

fn npm() -> TempDir {
    monorepo("readme.md", ("notes.md", ""))
}

fn yarn() -> TempDir {
    let dir = monorepo("yarn.lock", ("notes.md", ""));
    let _ = shell(dir.path(), "yarn install");
    dir
}

fn bun() -> TempDir {
    monorepo("bun.lock", ("notes.md", ""))
}

fn aube() -> TempDir {
    monorepo(
        "readme.md",
        ("aube-workspace.yaml", "packages:\n  - packages/*\n"),
    )
}

fn nub() -> TempDir {
    let dir = monorepo("readme.md", ("notes.md", ""));
    write(
        dir.path(),
        &[(
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"], "packageManager": "nub" }"#,
        )],
    );
    dir
}

fn runs_a_script_with_arguments(dir: &TempDir, name: &str) {
    let output = axle!(dir.path(), &["run", "arguments", "--", "--watch", "a b"]);
    let stdout = stdout(&output);
    let stderr = stderr(&output);
    if stderr.contains("isn't installed") {
        required(name, &stderr);
        return;
    }
    assert!(output.status.success(), "{name}: {stdout}{stderr}");
    assert!(
        stdout.contains(r#"["--watch","a b"]"#),
        "{name}: {stdout}{stderr}"
    );
}

#[test]
fn pnpm_runs_a_script_with_arguments() {
    runs_a_script_with_arguments(&pnpm(), "pnpm");
}

#[test]
fn npm_runs_a_script_with_arguments() {
    runs_a_script_with_arguments(&npm(), "npm");
}

#[test]
fn yarn_runs_a_script_with_arguments() {
    runs_a_script_with_arguments(&yarn(), "yarn");
}

#[test]
fn bun_runs_a_script_with_arguments() {
    runs_a_script_with_arguments(&bun(), "bun");
}

#[test]
fn aube_runs_a_script_with_arguments() {
    runs_a_script_with_arguments(&aube(), "aube");
}

#[test]
fn nub_runs_a_script_with_arguments() {
    runs_a_script_with_arguments(&nub(), "nub");
}

#[test]
fn names_nub_and_aube_when_they_run_the_tasks() {
    for (dir, name) in [(aube(), "aube"), (nub(), "nub")] {
        let output = axle!(dir.path(), &["run", "build", "--dry=json"]);
        let plan: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
        assert_eq!(plan["packageManager"], name, "{}", stdout(&output));
        let command = plan["tasks"][0]["command"].to_string();
        assert!(command.contains(name), "{name}: {command}");
    }
}

fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder)
            .expect("the folder is readable")
            .flatten()
        {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path
                    .strip_prefix(dir)
                    .expect("the file is inside the folder");
                found.insert(
                    name.to_string_lossy().replace('\\', "/"),
                    fs::read(&path).expect("the file is readable"),
                );
            }
        }
    }
    found
}

fn restores_what_a_run_made(dir: &TempDir, name: &str) {
    let cache = repo(&[]);
    let cache_dir = cache.path().to_str().expect("the path is UTF-8");
    let build = || {
        axle!(
            dir.path(),
            &["run", "build"],
            &[("AXLE_CACHE", ""), ("AXLE_CACHE_DIR", cache_dir)]
        )
    };
    let first = build();
    if stderr(&first).contains("isn't installed") {
        required(name, &stderr(&first));
        return;
    }
    assert!(first.status.success(), "{name}: {}", stderr(&first));
    let dist = dir.path().join("packages/a/dist");
    let made = files(&dist);
    assert_eq!(made.len(), 2, "{name}: {made:?}");
    fs::remove_dir_all(&dist).expect("the outputs are removable");
    let second = build();
    assert!(second.status.success(), "{name}: {}", stderr(&second));
    assert!(
        stdout(&second).contains("from the cache"),
        "{name}: {}",
        stdout(&second)
    );
    assert_eq!(files(&dist), made, "{name}");
}

#[test]
fn pnpm_restores_what_a_run_made() {
    restores_what_a_run_made(&pnpm(), "pnpm");
}

#[test]
fn npm_restores_what_a_run_made() {
    restores_what_a_run_made(&npm(), "npm");
}

#[test]
fn yarn_restores_what_a_run_made() {
    restores_what_a_run_made(&yarn(), "yarn");
}

#[test]
fn bun_restores_what_a_run_made() {
    restores_what_a_run_made(&bun(), "bun");
}

fn member(name: &str, dependency: &str, version: &str) -> String {
    format!(
        r#"{{ "name": "{name}", "version": "1.0.0", "dependencies": {{ "{dependency}": "{version}" }} }}"#
    )
}

fn reads_a_lockfile_change(name: &str, install: &str, extra: (&str, &str)) {
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (
            ".gitignore",
            "node_modules
.yarn
.pnp.*
",
        ),
        extra,
        ("packages/a/package.json", &member("a", "is-odd", "3.0.0")),
        ("packages/b/package.json", &member("b", "is-even", "1.0.0")),
    ]);
    let setup = shell(dir.path(), install);
    if !setup.status.success() {
        required(name, &stderr(&setup));
        return;
    }
    commit(dir.path(), "install");
    write(
        dir.path(),
        &[("packages/a/package.json", &member("a", "is-odd", "3.0.1"))],
    );
    let installed = shell(dir.path(), install);
    assert!(installed.status.success(), "{name}: {}", stderr(&installed));
    let output = axle!(dir.path(), &["affected", "--json"]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    assert_eq!(
        report["warnings"],
        serde_json::json!([]),
        "{name}: {report}"
    );
    let affected: Vec<&str> = report["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|package| package["name"].as_str())
        .collect();
    assert_eq!(affected, ["a"], "{name}: {report}");
}

#[test]
fn pnpm_reads_a_lockfile_change() {
    let workspaces = (
        "pnpm-workspace.yaml",
        "packages:
  - packages/*
",
    );
    reads_a_lockfile_change("pnpm", "pnpm install --lockfile-only", workspaces);
}

#[test]
fn npm_reads_a_lockfile_change() {
    reads_a_lockfile_change("npm", "npm install --package-lock-only", ("notes.md", ""));
}

#[test]
fn yarn_reads_a_lockfile_change() {
    reads_a_lockfile_change("yarn", "yarn install", ("yarn.lock", ""));
}

#[test]
fn bun_reads_a_lockfile_change() {
    reads_a_lockfile_change("bun", "bun install", ("notes.md", ""));
}

#[test]
fn aube_reads_a_lockfile_change() {
    let workspaces = ("aube-workspace.yaml", "packages:\n  - packages/*\n");
    reads_a_lockfile_change("aube", "aube install --lockfile-only", workspaces);
}

fn installs_a_pruned_package(
    name: &str,
    install: &str,
    [frozen, production]: [&str; 2],
    extra: (&str, &str),
) {
    let link = match name {
        "npm" => "*",
        "yarn" => "1.0.0",
        _ => "workspace:*",
    };
    let c = format!(
        r#"{{ "name": "c", "version": "1.0.0", "dependencies": {{ "a": "{link}" }}, "devDependencies": {{ "b": "{link}" }} }}"#
    );
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"], "devDependencies": { "left-pad": "1.3.0" } }"#,
        ),
        (
            ".gitignore",
            "node_modules\n.yarn\n.pnp.*\nout\nproduction\n",
        ),
        extra,
        ("packages/a/package.json", &member("a", "is-odd", "3.0.1")),
        ("packages/b/package.json", &member("b", "is-even", "1.0.0")),
        ("packages/c/package.json", &c),
    ]);
    let setup = shell(dir.path(), install);
    if !setup.status.success() {
        required(name, &stderr(&setup));
        return;
    }
    commit(dir.path(), "install");
    for (arguments, folder, command) in [
        (&["prune", "c", "--docker"][..], "out", frozen),
        (
            &[
                "prune",
                "c",
                "--docker",
                "--production",
                "--out",
                "production",
            ],
            "production",
            production,
        ),
    ] {
        let output = axle!(dir.path(), arguments);
        assert!(output.status.success(), "{name}: {}", stderr(&output));
        let installed = shell(&dir.path().join(folder).join("json"), command);
        assert!(
            installed.status.success(),
            "{name}: {command}: {}{}",
            String::from_utf8_lossy(&installed.stdout),
            stderr(&installed)
        );
    }
    let production = dir.path().join("production/full");
    assert!(!production.join("packages/b").exists(), "{name}");
    let lockfile = fs::read_dir(&production)
        .expect("the copy")
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().contains("lock"))
        .expect("a lockfile");
    let text = fs::read_to_string(lockfile.path()).expect("the lockfile");
    for gone in ["left-pad", "is-even"] {
        assert!(!text.contains(gone), "{name}: {gone}\n{text}");
    }
}

#[test]
fn pnpm_installs_a_pruned_package() {
    let workspaces = ("pnpm-workspace.yaml", "packages:\n  - packages/*\n");
    installs_a_pruned_package(
        "pnpm",
        "pnpm install --lockfile-only",
        [
            "pnpm install --frozen-lockfile",
            "pnpm install --frozen-lockfile --prod",
        ],
        workspaces,
    );
}

#[test]
fn npm_installs_a_pruned_package() {
    installs_a_pruned_package(
        "npm",
        "npm install --package-lock-only",
        ["npm ci", "npm ci --omit=dev"],
        ("notes.md", ""),
    );
}

#[test]
fn yarn_installs_a_pruned_package() {
    let classic = shell(Path::new("."), "yarn --version")
        .stdout
        .starts_with(b"1.");
    let frozen = if classic {
        [
            "yarn install --frozen-lockfile",
            "yarn install --frozen-lockfile --production",
        ]
    } else {
        [
            "yarn install --immutable",
            "yarn install --immutable && yarn workspaces focus --all --production",
        ]
    };
    installs_a_pruned_package("yarn", "yarn install", frozen, ("yarn.lock", ""));
}

#[test]
fn bun_installs_a_pruned_package() {
    installs_a_pruned_package(
        "bun",
        "bun install",
        [
            "bun install --frozen-lockfile",
            "bun install --frozen-lockfile --production",
        ],
        ("notes.md", ""),
    );
}

fn updates_the_lockfile_in_a_release(name: &str, install: &str, frozen: &str, extra: (&str, &str)) {
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (
            ".gitignore",
            "node_modules\n.yarn\n.pnp.*\n.gitconfig-for-tests\n",
        ),
        extra,
        (
            "packages/ui/package.json",
            r#"{ "name": "axle-release-ui", "version": "1.0.0" }"#,
        ),
        (
            "packages/app/package.json",
            r#"{ "name": "axle-release-app", "private": true, "dependencies": { "axle-release-ui": "^1.0.0" } }"#,
        ),
    ]);
    let setup = shell(dir.path(), install);
    if !setup.status.success() {
        required(name, &stderr(&setup));
        return;
    }
    commit(dir.path(), "install");
    let _ = git(dir.path(), &["tag", "axle-release-ui@1.0.0"]);
    write(dir.path(), &[("packages/ui/index.js", "export {}\n")]);
    commit(dir.path(), "feat(ui): start");
    let identity = git_identity(dir.path());
    let env: Vec<(&str, &str)> = identity
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let output = axle!(dir.path(), &["release"], &env);
    assert!(output.status.success(), "{name}: {}", stderr(&output));
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "", "{name}");
    let installed = shell(dir.path(), frozen);
    assert!(
        installed.status.success(),
        "{name}: {}{}",
        String::from_utf8_lossy(&installed.stdout),
        stderr(&installed)
    );
}

#[test]
fn pnpm_updates_the_lockfile_in_a_release() {
    updates_the_lockfile_in_a_release(
        "pnpm",
        "pnpm install --lockfile-only",
        "pnpm install --frozen-lockfile",
        (
            "pnpm-workspace.yaml",
            "packages:\n  - packages/*\nlinkWorkspacePackages: true\n",
        ),
    );
}

#[test]
fn npm_updates_the_lockfile_in_a_release() {
    updates_the_lockfile_in_a_release(
        "npm",
        "npm install --package-lock-only",
        "npm ci",
        ("notes.md", ""),
    );
}

#[test]
fn yarn_updates_the_lockfile_in_a_release() {
    let classic = shell(Path::new("."), "yarn --version")
        .stdout
        .starts_with(b"1.");
    let frozen = if classic {
        "yarn install --frozen-lockfile"
    } else {
        "yarn install --immutable"
    };
    updates_the_lockfile_in_a_release("yarn", "yarn install", frozen, ("yarn.lock", ""));
}

#[test]
fn aube_updates_the_lockfile_in_a_release() {
    updates_the_lockfile_in_a_release(
        "aube",
        "aube install --lockfile-only",
        "aube install --frozen-lockfile",
        (
            "aube-workspace.yaml",
            "packages:\n  - packages/*\nlinkWorkspacePackages: true\n",
        ),
    );
}

#[test]
fn bun_updates_the_lockfile_in_a_release() {
    updates_the_lockfile_in_a_release(
        "bun",
        "bun install",
        "bun install --frozen-lockfile",
        ("notes.md", ""),
    );
}
