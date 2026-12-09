use std::path::Path;

use axle_test_utils::{axle, stderr, stdout};

#[test]
fn prints_its_version() {
    let output = axle!(Path::new("."), &["--version"]);
    assert!(output.status.success());
    assert_eq!(
        stdout(&output).trim(),
        format!("axle {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn rejects_unknown_arguments() {
    let output = axle!(Path::new("."), &["--nope"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("unknown argument"));
}

#[test]
fn names_the_extra_argument_after_a_valid_option() {
    let output = axle!(Path::new("."), &["--version", "extra"]);
    assert!(!output.status.success());
    let stderr = stderr(&output);
    assert!(stderr.contains("unknown command 'extra'"), "{stderr}");
}

#[test]
fn suggests_the_command_or_option_that_was_meant() {
    let output = axle!(Path::new("."), &["lst"]);
    assert_eq!(
        stderr(&output),
        "error: unknown command 'lst'\nhint: Did you mean axle list? Run axle --help to see the commands you can use.\n"
    );
    let output = axle!(Path::new("."), &["why", "web#build"]);
    assert_eq!(
        stderr(&output),
        "error: unknown command 'web#build'\nhint: Run axle why --help to see what it takes.\n"
    );
    let output = axle!(Path::new("."), &["list", "--jsn"]);
    assert_eq!(
        stderr(&output),
        "error: unknown argument '--jsn'\nhint: Did you mean --json? Run axle list --help to see what it takes.\n"
    );
}

#[test]
fn shows_what_why_can_explain() {
    let output = axle!(Path::new("."), &["why"]);
    assert!(output.status.success());
    assert!(
        stdout(&output).contains("Usage: axle why"),
        "{}",
        stdout(&output)
    );
    assert!(stdout(&output).contains("affected"), "{}", stdout(&output));
}
