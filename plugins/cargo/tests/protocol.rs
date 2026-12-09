#[path = "../src/testing.rs"]
mod testing;

use std::io::Write;
use std::process::{Command, Stdio};

use testing::Repository;

#[test]
fn speaks_the_protocol_on_standard_input_and_output() {
    let repository = Repository::new(&[
        (
            "café/api/Cargo.toml",
            "[package]\nname = \"api\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("café/api/src/lib.rs", ""),
    ]);
    repository.git(&["init", "--quiet"]);
    let root = repository.path().join("café");
    let root = root.to_string_lossy().replace('\\', "\\\\");
    let mut plugin = Command::new(env!("CARGO_BIN_EXE_axle-plugin-cargo"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the plugin starts");
    let input = format!(
        concat!(
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{{\"protocol\":1,\"axle\":\"0\",\"root\":\"{}\",\"settings\":{{}}}}}}\n",
            "{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"discover\",\"params\":{{\"projects\":[]}}}}\n",
            "{{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"shutdown\"}}\n",
            "{{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}}\n",
        ),
        root
    );
    plugin
        .stdin
        .take()
        .expect("standard input")
        .write_all(input.as_bytes())
        .expect("written");
    let output = plugin.wait_with_output().expect("the plugin exits");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).expect("UTF-8");
    assert!(!text.contains('\r'));
    let answers: Vec<&str> = text.lines().collect();
    assert_eq!(
        answers[0],
        r#"{"id":1,"jsonrpc":"2.0","result":{"capabilities":["discover","tasks"],"protocol":1,"watch":["**/Cargo.toml","**/Cargo.lock","**/.gitignore"]}}"#
    );
    assert_eq!(
        answers[1],
        r#"{"id":2,"jsonrpc":"2.0","result":{"lockfiles":[],"projects":[{"dependencies":[],"folder":"api","lockfile":[],"name":"api"}]}}"#
    );
    assert_eq!(answers[2], r#"{"id":3,"jsonrpc":"2.0","result":null}"#);
    assert_eq!(answers.len(), 3);
}
