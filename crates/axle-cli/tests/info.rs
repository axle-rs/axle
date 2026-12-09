use std::path::Path;

use axle_test_utils::{axle, repo, stderr, stdout};
use serde_json::Value;

fn json(output: &std::process::Output) -> Value {
    serde_json::from_str(&stdout(output)).expect("the output is JSON")
}

#[test]
fn describes_axle_the_repository_and_its_tools() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"], "packageManager": "npm@11.0.0" }"#,
        ),
        ("packages/web/package.json", r#"{ "name": "web" }"#),
        ("packages/api/package.json", r#"{ "name": "api" }"#),
        (
            "axle.toml",
            "[cache.remote]\nurl = \"https://robot:secret@cache.example.com/acme\"\n",
        ),
    ]);
    let output = axle!(dir.path(), &["info", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(report["axle"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(report["axle"]["os"], std::env::consts::OS);
    assert_eq!(report["repository"]["packageManager"]["name"], "npm");
    assert_eq!(report["repository"]["packages"], 2);
    assert_eq!(report["cache"]["remote"], "https://cache.example.com/acme");
    assert!(!stdout(&output).contains("secret"));
    assert!(report["tools"]["node"].is_string(), "{report}");
    let text = axle!(dir.path(), &["info"]);
    assert!(text.status.success(), "{}", stderr(&text));
    for line in ["Version:", "Package manager: npm", "Packages:        2"] {
        assert!(stdout(&text).contains(line), "{}", stdout(&text));
    }
}

#[test]
fn says_when_there_is_no_repository() {
    let dir = repo(&[]);
    let output = axle!(dir.path(), &["info", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(json(&output)["repository"], Value::Null);
}

#[test]
fn prints_a_completion_script_for_each_shell() {
    for (shell, expected) in [
        ("bash", "_axle()"),
        ("zsh", "#compdef axle"),
        ("fish", "complete -c axle"),
        ("powershell", "Register-ArgumentCompleter"),
        ("elvish", "edit:completion:arg-completer[axle]"),
    ] {
        let output = axle!(Path::new("."), &["completion", shell]);
        assert!(output.status.success(), "{}", stderr(&output));
        let script = stdout(&output);
        assert!(script.contains(expected), "{shell}: {script}");
        assert!(script.contains("affected"), "{shell}");
    }
}
