use std::fmt::Write as _;
use std::io::Write;
use std::process::Stdio;

use axle_test_utils::{axle, axle_command, repo};
use serde_json::{Value, json};

fn framed(messages: &[Value]) -> String {
    messages.iter().fold(String::new(), |mut framed, message| {
        let body = message.to_string();
        let _ = write!(framed, "Content-Length: {}\r\n\r\n{body}", body.len());
        framed
    })
}

#[test]
fn answers_an_editor_over_standard_input_and_output() {
    let root = repo(&[("package.json", r#"{ "name": "app" }"#)]);
    let mut child = axle_command(env!("CARGO_BIN_EXE_axle"), root.path(), &["lsp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("axle lsp starts");
    child
        .stdin
        .take()
        .expect("standard input")
        .write_all(
            framed(&[
                json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "capabilities": {} } }),
                json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
                json!({ "jsonrpc": "2.0", "id": 2, "method": "shutdown" }),
                json!({ "jsonrpc": "2.0", "method": "exit" }),
            ])
            .as_bytes(),
        )
        .expect("written");
    let output = child.wait_with_output().expect("axle lsp ends");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(stdout.contains(r#""definitionProvider":true"#), "{stdout}");
    assert!(stdout.contains(r#""name":"axle""#), "{stdout}");
    assert!(stdout.contains(r#""id":2"#), "{stdout}");
}

#[test]
fn says_when_the_editor_goes_away() {
    let root = repo(&[("package.json", r#"{ "name": "app" }"#)]);
    let output = axle!(root.path(), &["lsp"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("the language server stopped"), "{stderr}");
    assert!(
        stderr.contains("Restart the language server from the editor."),
        "{stderr}"
    );
}
