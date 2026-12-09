use std::fs;
use std::path::Path;

use axle_test_utils::{TempDir, axle, events, read, repo, stderr, stdout};

fn reads_a_secret() -> TempDir {
    repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        ("packages/app/package.json", r#"{ "name": "app" }"#),
        ("packages/app/src/a.txt", "a\n"),
        ("packages/app/secret.txt", "s\n"),
        ("packages/app/node_modules/tool/index.txt", "t\n"),
        (
            "packages/app/axle.toml",
            "[tasks.build]\ncommand = \"cat src/a.txt secret.txt node_modules/tool/index.txt > made.txt && cat made.txt\"\ninputs = [\"src/**\"]\n",
        ),
    ])
}

fn warnings(output: &str) -> Vec<(String, String, Option<String>)> {
    events(output)
        .iter()
        .filter(|event| event["event"] == "input-warning")
        .map(|event| {
            (
                event["task"].as_str().unwrap_or_default().to_owned(),
                event["reason"].as_str().unwrap_or_default().to_owned(),
                event["file"].as_str().map(str::to_owned),
            )
        })
        .collect()
}

#[cfg(target_os = "linux")]
#[test]
fn reports_files_a_task_reads_that_arent_among_its_inputs() {
    let dir = reads_a_secret();
    let output = axle!(dir.path(), &["run", "build", "--check-inputs", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        warnings(&stdout(&output)),
        [(
            "app#build".to_owned(),
            "read".to_owned(),
            Some("packages/app/secret.txt".to_owned())
        )]
    );
    let text = axle!(dir.path(), &["run", "build", "--check-inputs"]);
    assert!(
        stderr(&text)
            .contains("app#build: read packages/app/secret.txt, which isn't among its inputs"),
        "{}",
        stderr(&text)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn fails_the_task_when_asked_to() {
    let dir = reads_a_secret();
    let output = axle!(dir.path(), &["run", "build", "--check-inputs=error"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output)
            .contains("Axle failed this task: it read files that aren't among its inputs"),
        "{}",
        stdout(&output)
    );
    let flag_wins = axle!(
        dir.path(),
        &["run", "build", "--check-inputs=error"],
        &[("AXLE_CHECK_INPUTS", "off")]
    );
    assert_eq!(flag_wins.status.code(), Some(1));
    let off = axle!(
        dir.path(),
        &["run", "build"],
        &[("AXLE_CHECK_INPUTS", "off")]
    );
    assert!(off.status.success(), "{}", stderr(&off));
}

#[cfg(not(target_os = "linux"))]
#[test]
fn says_that_tracing_needs_linux() {
    let dir = reads_a_secret();
    for (args, settings) in [
        (
            &[
                "run",
                "build",
                "--check-inputs",
                "--check-inputs-with=tracing",
            ][..],
            &[][..],
        ),
        (
            &["run", "build", "--check-inputs-with=tracing"][..],
            &[("AXLE_CHECK_INPUTS", "warn")][..],
        ),
        (
            &["run", "build", "--check-inputs"][..],
            &[("AXLE_CHECK_INPUTS_WITH", "tracing")][..],
        ),
    ] {
        let output = axle!(dir.path(), args, settings);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            stderr(&output)
                .starts_with("error: tracing the files tasks read only works on Linux, not on "),
            "{}",
            stderr(&output)
        );
    }
}

const BUILD: &str = r"import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { value } from 'tool';
const extra = existsSync('extra.txt') ? readFileSync('extra.txt', 'utf8') : 'none\n';
mkdirSync('dist', { recursive: true });
writeFileSync('dist/out.txt', readFileSync('src/a.txt', 'utf8') + value + extra);
";

fn builds(settings: &str) -> TempDir {
    repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (
            "node_modules/tool/package.json",
            r#"{ "name": "tool", "type": "module", "exports": "./index.js" }"#,
        ),
        (
            "node_modules/tool/index.js",
            "export const value = 'tool\\n';\n",
        ),
        ("packages/app/package.json", r#"{ "name": "app" }"#),
        ("packages/app/src/a.txt", "a\n"),
        ("packages/app/extra.txt", "extra\n"),
        ("packages/app/build.mjs", BUILD),
        ("packages/app/axle.toml", settings),
    ])
}

fn sandboxed(dir: &Path, args: &[&str]) -> std::process::Output {
    let folder = repo(&[]);
    let temporary = folder.path().to_string_lossy().into_owned();
    let mut all = vec!["run", "build", "--check-inputs-with=sandbox"];
    all.extend_from_slice(args);
    let output = axle!(
        dir,
        &all,
        &[
            ("TMP", temporary.as_str()),
            ("TEMP", temporary.as_str()),
            ("TMPDIR", temporary.as_str()),
        ]
    );
    assert_eq!(
        fs::read_dir(folder.path()).expect("the folder").count(),
        0,
        "the copy is left behind"
    );
    output
}

#[test]
fn reports_a_task_that_fails_with_only_its_inputs() {
    let dir = builds(
        "[tasks.build]\ncommand = \"node build.mjs && node -e \\\"require('fs').readFileSync('extra.txt')\\\"\"\ninputs = [\"src/**\", \"build.mjs\"]\noutputs = [\"dist/**\"]\n",
    );
    let output = sandboxed(dir.path(), &["--check-inputs", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        warnings(&stdout(&output)),
        [("app#build".to_owned(), "failed".to_owned(), None)]
    );
    assert!(
        stdout(&output).contains(
            "Axle ran this task again with only its inputs, and it failed with exit code 1:"
        ),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        read(dir.path(), "packages/app/dist/out.txt"),
        "a\ntool\nextra\n"
    );
    let failed = sandboxed(dir.path(), &["--check-inputs=error", "--force", "--json"]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(
        stdout(&failed)
            .contains("Axle failed this task: it didn't do the same with only its inputs"),
        "{}",
        stdout(&failed)
    );
}

#[test]
fn reports_outputs_that_differ_with_only_its_inputs() {
    let dir = builds(
        "[tasks.build]\ncommand = \"node build.mjs\"\ninputs = [\"src/**\", \"build.mjs\"]\noutputs = [\"dist/**\"]\n",
    );
    let output = sandboxed(dir.path(), &["--check-inputs", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        warnings(&stdout(&output)),
        [(
            "app#build".to_owned(),
            "differs".to_owned(),
            Some("packages/app/dist/out.txt".to_owned())
        )]
    );
    let text = sandboxed(dir.path(), &["--check-inputs", "--force"]);
    assert!(
        stderr(&text).contains(
            "app#build: wrote a different packages/app/dist/out.txt when given only its inputs"
        ),
        "{}",
        stderr(&text)
    );
    assert_eq!(
        read(dir.path(), "packages/app/dist/out.txt"),
        "a\ntool\nextra\n"
    );
    assert!(!dir.path().join("packages/app/node_modules").exists());
}

#[test]
fn leaves_a_task_that_declares_its_inputs_alone() {
    let declared = builds(
        "[tasks.build]\ncommand = \"node build.mjs\"\ninputs = [\"src/**\", \"build.mjs\", \"extra.txt\"]\noutputs = [\"dist/**\"]\n",
    );
    let output = sandboxed(declared.path(), &["--check-inputs=error", "--json"]);
    assert!(output.status.success(), "{}", stdout(&output));
    assert_eq!(warnings(&stdout(&output)), []);
    let uncached = builds(
        "[tasks.build]\ncommand = \"node build.mjs\"\ninputs = [\"src/**\", \"build.mjs\"]\noutputs = [\"dist/**\"]\ncache = false\n",
    );
    let output = sandboxed(uncached.path(), &["--check-inputs=error", "--json"]);
    assert!(output.status.success(), "{}", stdout(&output));
    assert_eq!(warnings(&stdout(&output)), []);
}

#[test]
fn gives_a_task_the_outputs_of_the_tasks_it_waits_for() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        ("packages/lib/package.json", r#"{ "name": "lib" }"#),
        (
            "packages/lib/build.mjs",
            "import { mkdirSync, writeFileSync } from 'node:fs';\nmkdirSync('dist', { recursive: true });\nwriteFileSync('dist/index.txt', 'lib\\n');\n",
        ),
        (
            "packages/lib/axle.toml",
            "[tasks.build]\ncommand = \"node build.mjs\"\noutputs = [\"dist/**\"]\n",
        ),
        (
            "packages/app/package.json",
            r#"{ "name": "app", "dependencies": { "lib": "*" } }"#,
        ),
        (
            "packages/app/build.mjs",
            "import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';\nmkdirSync('dist', { recursive: true });\nwriteFileSync('dist/out.txt', readFileSync('../lib/dist/index.txt', 'utf8'));\n",
        ),
        (
            "packages/app/axle.toml",
            "[tasks.build]\ncommand = \"node build.mjs\"\ndependsOn = [\"^build\"]\noutputs = [\"dist/**\"]\n",
        ),
    ]);
    let output = sandboxed(dir.path(), &["--check-inputs=error", "--json"]);
    assert!(output.status.success(), "{}", stdout(&output));
    assert_eq!(warnings(&stdout(&output)), []);
    assert_eq!(read(dir.path(), "packages/app/dist/out.txt"), "lib\n");
}
