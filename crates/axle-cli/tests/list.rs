use std::path::{Path, PathBuf};
use std::process::Output;

use axle_test_utils::{axle_command, stderr, stdout};
use serde_json::Value;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

fn axle_list_with(folder: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    axle_command(env!("CARGO_BIN_EXE_axle"), folder, &["list"])
        .args(args)
        .envs(env.iter().copied())
        .output()
        .expect("the axle binary runs")
}

fn axle_list(folder: &Path, args: &[&str]) -> Output {
    axle_list_with(folder, args, &[])
}

const ESCAPE: char = '\u{1b}';

fn read_json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("the output is JSON")
}

#[test]
fn prints_the_expected_json_for_every_fixture() {
    let entries = std::fs::read_dir(fixtures()).expect("the fixtures folder exists");
    let mut checked = 0;
    for entry in entries.map(|entry| entry.expect("the fixture entry is readable")) {
        if !entry.file_type().expect("the fixture has a type").is_dir()
            || ["ci", "lockfiles", "plugins", "templates"]
                .contains(&entry.file_name().to_str().unwrap_or_default())
        {
            continue;
        }
        let folder = entry.path();
        let expected =
            read_json(&std::fs::read(folder.join("expected.json")).expect("expected.json exists"));
        let output = axle_list(&folder, &["--json"]);
        let actual = read_json(&output.stdout);
        if let Some(error) = expected.get("error") {
            assert!(!output.status.success(), "{} should fail", folder.display());
            assert_eq!(
                actual["error"]["file"],
                error["file"],
                "{}",
                folder.display()
            );
        } else {
            assert!(
                output.status.success(),
                "{} should succeed",
                folder.display()
            );
            assert_eq!(actual, expected, "{}", folder.display());
        }
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn describes_each_package_in_its_own_block() {
    let output = axle_list(&fixtures().join("pnpm"), &[]);
    assert!(output.status.success());
    let stdout = stdout(&output);
    let (found, rest) = stdout.split_once('\n').expect("a first line");
    assert!(
        found.starts_with("Axle found 2 packages in ") && found.ends_with("pnpm."),
        "{found}"
    );
    assert_eq!(
        rest,
        "The monorepo is managed with pnpm.\n\
         \n\
         @fixture/web\n  \
           Folder:      apps/web\n  \
           Scripts:     build, test\n  \
           Depends on:  @fixture/ui\n\
         \n\
         @fixture/ui\n  \
           Folder:      packages/ui\n  \
           Scripts:     build\n  \
           Depends on:  no other package here\n\
         \n\
         Scripts are the commands in a package's package.json that you can run, like build or test.\n\
         Depends on lists the packages in this repository that a package uses, so they have to be built before it.\n"
    );
}

#[test]
fn says_none_for_a_package_without_scripts() {
    let output = axle_list(&fixtures().join("yarn"), &[]);
    let stdout = stdout(&output);
    assert!(
        stdout.contains("The monorepo is managed with Yarn.\n"),
        "{stdout}"
    );
    assert!(
        stdout.contains("@fixture/types\n  Folder:      packages/types\n  Scripts:     none\n"),
        "{stdout}"
    );
}

#[test]
fn explains_a_broken_file_and_how_to_fix_it() {
    let output = axle_list(&fixtures().join("broken-package-json"), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "error: packages/bad/package.json has a mistake at line 5, column 1: \
         the file ends too early, so a closing } or ] is probably missing\n\
         hint: Fix the mistake at that spot, then run axle again.\n"
    );
}

#[test]
fn reports_a_broken_file_as_json() {
    let output = axle_list(&fixtures().join("broken-package-json"), &["--json"]);
    assert_eq!(output.status.code(), Some(1));
    let error = &read_json(&output.stdout)["error"];
    assert_eq!(error["line"], 5);
    assert!(error["column"].is_u64());
    assert!(
        error["message"]
            .as_str()
            .is_some_and(|message| !message.is_empty())
    );
}

#[test]
fn rejects_unknown_list_options() {
    let output = axle_list(&fixtures().join("pnpm"), &["--nope"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("unknown argument '--nope'"));
    assert!(stderr(&output).contains("axle list --help"));
}

#[test]
fn prints_plain_text_when_the_output_is_not_a_terminal() {
    let output = axle_list(&fixtures().join("broken-package-json"), &[]);
    assert!(!stderr(&output).contains(ESCAPE));
    let output = axle_list(&fixtures().join("pnpm"), &[]);
    assert!(!stdout(&output).contains(ESCAPE));
}

#[test]
fn adds_colours_and_icons_when_colour_is_forced() {
    let force = [("CLICOLOR_FORCE", "1")];
    let output = axle_list_with(&fixtures().join("pnpm"), &[], &force);
    assert!(stdout(&output).contains(ESCAPE));
    let output = axle_list_with(&fixtures().join("broken-package-json"), &[], &force);
    let stderr = stderr(&output);
    assert!(stderr.contains("✗ error:"), "{stderr}");
    assert!(stderr.contains("→ hint:"), "{stderr}");
}

#[test]
fn leaves_out_colours_and_icons_when_no_color_is_set() {
    let settings = [("CLICOLOR_FORCE", "1"), ("NO_COLOR", "1")];
    let output = axle_list_with(&fixtures().join("broken-package-json"), &[], &settings);
    let stderr = stderr(&output);
    assert!(stderr.starts_with("error: "), "{stderr}");
    assert!(!stderr.contains(ESCAPE), "{stderr}");
}

#[test]
fn never_colours_json() {
    let force = [("CLICOLOR_FORCE", "1")];
    for fixture in ["pnpm", "broken-package-json"] {
        let output = axle_list_with(&fixtures().join(fixture), &["--json"], &force);
        assert!(!stdout(&output).contains(ESCAPE));
    }
}

#[test]
fn names_the_argument_it_does_not_know() {
    let output = axle_list(&fixtures().join("pnpm"), &["extra"]);
    assert!(!output.status.success());
    let stderr = stderr(&output);
    assert!(stderr.contains("unknown argument 'extra'"), "{stderr}");
}

#[cfg(unix)]
#[test]
fn reports_a_missing_current_folder_with_a_null_file() {
    let dir = axle_test_utils::repo(&[("gone/file", "")]);
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!(
            "cd gone && rm file && rmdir ../gone && exec {} list --json",
            env!("CARGO_BIN_EXE_axle")
        ))
        .current_dir(dir.path())
        .output()
        .expect("the shell runs");
    assert_eq!(output.status.code(), Some(1));
    let error = &read_json(&output.stdout)["error"];
    assert!(error["file"].is_null(), "{error}");
}

#[test]
fn reports_unknown_options_as_json() {
    let output = axle_list(&fixtures().join("npm"), &["--json", "--nope"]);
    assert_eq!(output.status.code(), Some(1));
    let error = &read_json(&output.stdout)["error"];
    assert_eq!(error["message"], "unknown argument '--nope'");
    assert_eq!(error["hint"], "Run axle list --help to see what it takes.");
    assert!(error["file"].is_null());
}

fn listed_packages(folder: &Path, selector: &str) -> Vec<String> {
    let output = axle_list(folder, &["--json", "--filter", selector]);
    assert!(output.status.success(), "{}", stderr(&output));
    read_json(&output.stdout)["packages"]
        .as_array()
        .expect("a list of packages")
        .iter()
        .map(|package| package["name"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn run_packages(folder: &Path, selector: &str) -> Vec<String> {
    let output = axle_command(
        env!("CARGO_BIN_EXE_axle"),
        folder,
        &["run", "build", "--only", "--dry=json", "--filter", selector],
    )
    .output()
    .expect("the axle binary runs");
    assert!(output.status.success(), "{}", stderr(&output));
    let mut packages: Vec<String> = read_json(&output.stdout)["tasks"]
        .as_array()
        .expect("a list of tasks")
        .iter()
        .map(|task| task["package"].as_str().unwrap_or_default().to_owned())
        .collect();
    packages.sort_unstable();
    packages
}

#[test]
fn lists_the_packages_a_filter_chooses_as_axle_run_does() {
    let folder = fixtures().join("pnpm");
    for selector in [
        "@fixture/web",
        "@fixture/web...",
        "...@fixture/ui",
        "./packages/*",
        "!@fixture/ui",
    ] {
        let mut listed = listed_packages(&folder, selector);
        listed.sort_unstable();
        assert_eq!(listed, run_packages(&folder, selector), "{selector}");
    }
    let output = axle_list(&folder, &["--filter", "@fixture/web"]);
    let text = stdout(&output);
    assert!(text.contains("matching the filter"), "{text}");
    assert!(
        !text.lines().any(|line| line.starts_with("@fixture/ui")),
        "{text}"
    );
}

#[test]
fn lists_tasks_with_their_commands() {
    let folder = fixtures().join("pnpm");
    let output = axle_list_with(&folder, &["--tasks"], &[("NO_COLOR", "1")]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.lines()
            .any(|line| line.starts_with("@fixture/web#build") && line.ends_with("echo build")),
        "{text}"
    );
    assert!(text.contains("@fixture/ui#build"), "{text}");

    let output = axle_list(
        &folder,
        &["--tasks", "build", "--json", "--filter", "@fixture/ui"],
    );
    let tasks: Vec<Value> = read_json(&output.stdout)["tasks"]
        .as_array()
        .expect("a list of tasks")
        .clone();
    assert_eq!(tasks.len(), 1, "{tasks:?}");
    assert_eq!(tasks[0]["task"], "@fixture/ui#build");
    assert_eq!(tasks[0]["command"], "echo build");

    let output = axle_list(&folder, &["--tasks", "deploy"]);
    assert_eq!(stdout(&output).trim(), "No tasks match.");
}
