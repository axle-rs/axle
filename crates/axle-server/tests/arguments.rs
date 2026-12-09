use std::process::Command;

fn run(arguments: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_axle-server"))
        .args(arguments)
        .env_remove("AXLE_SERVER_TOKENS")
        .env_remove("AXLE_SERVER_OPEN")
        .output()
        .expect("axle-server runs");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn lists_its_variables_with_help() {
    let (success, stdout, _) = run(&["--help"]);
    assert!(success);
    for name in [
        "AXLE_SERVER_TOKENS",
        "AXLE_SERVER_STORAGE",
        "AXLE_SERVER_MAX_CONNECTIONS",
    ] {
        assert!(stdout.contains(name), "{stdout}");
    }
}

#[test]
fn prints_its_version() {
    let (success, stdout, _) = run(&["--version"]);
    assert!(success);
    assert_eq!(
        stdout,
        format!("axle-server {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn refuses_an_argument_it_does_not_know() {
    let (success, stdout, stderr) = run(&["--port", "9000"]);
    assert!(!success);
    assert_eq!(stdout, "");
    assert!(
        stderr.starts_with(
            "error: axle-server takes no arguments but --help and --version, and got --port 9000\n"
        ),
        "{stderr}"
    );
}
