use std::process::Output;

use axle_test_utils::{TempDir, axle, axle_command, git_fixture, stderr, stdout, write};
use serde_json::Value;

fn fixture() -> TempDir {
    git_fixture("test-impact")
}

fn changed(dir: &TempDir, file: &str) {
    write(dir.path(), &[(file, "export const changed = true\n")]);
}

fn json(output: &Output) -> Value {
    assert!(output.status.success(), "{}", stderr(output));
    serde_json::from_slice(&output.stdout).expect("the output is JSON")
}

fn planned(dir: &TempDir, args: &[&str]) -> Vec<(String, Vec<String>, String)> {
    let mut all = vec!["run", "test", "--dry=json"];
    all.extend_from_slice(args);
    json(&axle!(dir.path(), &all))["tasks"]
        .as_array()
        .expect("a list of tasks")
        .iter()
        .map(|task| {
            let command = task["command"]
                .as_array()
                .expect("a command")
                .iter()
                .skip_while(|part| *part != "--")
                .skip(1)
                .map(|part| part.as_str().unwrap_or_default().to_owned())
                .collect();
            (
                task["task"].as_str().unwrap_or_default().to_owned(),
                command,
                task["hash"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

fn commands(dir: &TempDir, args: &[&str]) -> Vec<(String, Vec<String>)> {
    planned(dir, args)
        .into_iter()
        .map(|(task, command, _)| (task, command))
        .collect()
}

fn pair(task: &str, files: &[&str]) -> (String, Vec<String>) {
    (
        task.to_owned(),
        files.iter().map(|file| (*file).to_owned()).collect(),
    )
}

#[test]
fn runs_only_the_test_files_a_change_reaches_across_packages() {
    let dir = fixture();
    changed(&dir, "packages/ui/src/button.ts");
    assert_eq!(
        commands(&dir, &["--affected"]),
        [
            pair("@acme/ui#test", &["src/button.test.ts"]),
            pair("@acme/web#test", &["src/button.test.tsx"]),
        ]
    );
    let output = axle!(dir.path(), &["run", "test", "--affected"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let printed = stdout(&output);
    assert!(
        printed.contains(r#"@acme/web#test  ["src/button.test.tsx"]"#),
        "{printed}"
    );
    assert!(
        printed.contains(r#"@acme/ui#test   ["src/button.test.ts"]"#),
        "{printed}"
    );
}

#[test]
fn runs_every_test_without_affected_or_when_a_change_reaches_no_test() {
    let dir = fixture();
    assert_eq!(
        commands(&dir, &[]),
        [
            pair("@acme/docs#test", &[]),
            pair("@acme/ui#test", &[]),
            pair("@acme/web#test", &[]),
        ]
    );
    write(dir.path(), &[("packages/ui/README.md", "# Changed\n")]);
    let output = axle!(dir.path(), &["run", "test", "--affected", "--dry"]);
    assert!(
        stdout(&output).contains(
            "Tests:      every test, since packages/ui/README.md changed, and none of its test files import it"
        ),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        commands(&dir, &["--affected"]),
        [
            pair("@acme/ui#test", &[]),
            pair("@acme/web#test", &["src/button.test.tsx"]),
        ]
    );
}

#[test]
fn hashes_a_selection_apart_from_a_full_run() {
    let dir = fixture();
    changed(&dir, "packages/ui/src/button.ts");
    let hash = |args: &[&str]| {
        planned(&dir, args)
            .into_iter()
            .find(|(task, _, _)| task == "@acme/web#test")
            .map(|(_, _, hash)| hash)
            .expect("web#test is planned")
    };
    assert_ne!(hash(&["--affected"]), hash(&[]));
    assert_eq!(hash(&["--affected"]), hash(&["--affected"]));
}

#[test]
fn lists_the_test_files_a_change_reaches() {
    let dir = fixture();
    changed(&dir, "packages/ui/src/button.ts");
    let output = axle!(dir.path(), &["affected", "--files"]);
    assert_eq!(
        stdout(&output),
        "Comparing with main: 1 file changed in 1 package, which 1 other depends on.\n\n@acme/ui#test  1 test file the change reaches\n  packages/ui/src/button.test.ts\n\n@acme/web#test  1 test file the change reaches\n  apps/web/src/button.test.tsx\n"
    );
    let report = json(&axle!(dir.path(), &["affected", "--files", "--json"]));
    assert_eq!(report["task"], "test");
    let web = &report["tasks"][1];
    assert_eq!(web["task"], "@acme/web#test");
    assert_eq!(web["runs"], "some");
    assert_eq!(web["tests"][0]["file"], "apps/web/src/button.test.tsx");
    assert_eq!(web["tests"][0]["reaches"][0], "packages/ui/src/button.ts");
}

#[test]
fn explains_why_a_test_file_is_affected() {
    let dir = fixture();
    changed(&dir, "packages/ui/src/button.ts");
    let output = axle!(
        dir.path(),
        &["why", "affected", "apps/web/src/button.test.tsx"]
    );
    assert_eq!(
        stdout(&output),
        "apps/web/src/button.test.tsx is affected because packages/ui/src/button.ts changed, and it imports it:\n\n  apps/web/src/button.test.tsx → @acme/ui → packages/ui/src/button.ts\n"
    );
    let output = axle!(
        dir.path(),
        &["why", "affected", "apps/web/src/format.test.ts"]
    );
    assert_eq!(
        stdout(&output),
        "apps/web/src/format.test.ts isn't affected: neither it nor anything it imports, directly or through other files, changed since main.\n"
    );
}

#[test]
fn shares_the_requested_tasks_between_shards_once_each() {
    let dir = fixture();
    write(
        dir.path(),
        &[(
            "axle.toml",
            "[tasks.test]\narguments = [\"{testFiles}\"]\ndependsOn = []\n",
        )],
    );
    let mut seen: Vec<String> = Vec::new();
    for shard in ["1/2", "2/2"] {
        let tasks = commands(&dir, &["--shard", shard]);
        assert!(!tasks.is_empty(), "{shard}");
        seen.extend(tasks.into_iter().map(|(task, _)| task));
    }
    seen.sort();
    let mut all: Vec<String> = commands(&dir, &[])
        .into_iter()
        .map(|(task, _)| task)
        .collect();
    all.sort();
    assert_eq!(seen, all);
}

#[test]
fn splits_a_task_by_its_test_files_across_shards() {
    let dir = fixture();
    write(
        dir.path(),
        &[(
            "axle.toml",
            "[tasks.test]\narguments = [\"{testFiles}\"]\nsplit = true\n",
        )],
    );
    let mut files: Vec<String> = Vec::new();
    for shard in ["1/2", "2/2"] {
        for (task, listed) in commands(&dir, &["--shard", shard]) {
            assert!(!listed.is_empty(), "{task} in {shard} got no files");
            files.extend(listed.into_iter().map(|file| format!("{task} {file}")));
        }
    }
    files.sort();
    assert_eq!(
        files,
        [
            "@acme/docs#test src/page.test.ts",
            "@acme/ui#test src/button.test.ts",
            "@acme/ui#test src/card.test.ts",
            "@acme/web#test src/button.test.tsx",
            "@acme/web#test src/format.test.ts",
        ]
    );
}

#[test]
fn refuses_a_shard_out_of_range() {
    let dir = fixture();
    let output = axle!(dir.path(), &["run", "test", "--shard", "3/2"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("'3/2' isn't a value for --shard"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn takes_the_shard_from_axle_shard() {
    let dir = fixture();
    let shard = |value: &str| {
        axle_command(
            env!("CARGO_BIN_EXE_axle"),
            dir.path(),
            &["run", "test", "--dry=json"],
        )
        .env("AXLE_SHARD", value)
        .output()
        .expect("axle runs")
    };
    let tasks = |output: &Output| -> Vec<String> {
        json(output)["tasks"]
            .as_array()
            .expect("a list of tasks")
            .iter()
            .map(|task| task["task"].as_str().unwrap_or_default().to_owned())
            .collect()
    };
    let from_flag: Vec<String> = commands(&dir, &["--shard", "2/3"])
        .into_iter()
        .map(|(task, _)| task)
        .collect();
    assert_eq!(tasks(&shard("2/3")), from_flag);
    let wrong = shard("4/3");
    assert!(!wrong.status.success());
    assert!(
        stdout(&wrong).contains("'4/3' in AXLE_SHARD isn't a value for --shard"),
        "{}",
        stdout(&wrong)
    );
}
