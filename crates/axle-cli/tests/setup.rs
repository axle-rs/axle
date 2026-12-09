use std::fs;
use std::path::Path;
use std::process::Output;

use axle_test_utils::{axle_command, repo, stderr, stdout};
use serde_json::{Value, json};

const ROOT: &str = r#"{ "name": "root", "private": true }"#;
const LAUNCHER: &str = "node_modules/@axle-rs/axle/bin/axle.js";

fn setup(dir: &Path, args: &[&str]) -> Output {
    axle_command(env!("CARGO_BIN_EXE_axle"), dir, &["setup", "agents"])
        .args(args)
        .output()
        .expect("the axle binary runs")
}

fn read(dir: &Path, file: &str) -> Value {
    serde_json::from_str(&fs::read_to_string(dir.join(file)).expect("the file is written"))
        .expect("the file is JSON")
}

#[test]
fn writes_each_agents_file_and_changes_nothing_the_second_time() {
    let dir = repo(&[("package.json", ROOT)]);
    let output = setup(dir.path(), &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let server = json!({ "command": "axle", "args": ["mcp"] });
    assert_eq!(
        read(dir.path(), ".mcp.json"),
        json!({ "mcpServers": { "axle": server } })
    );
    assert_eq!(
        read(dir.path(), ".cursor/mcp.json"),
        json!({ "mcpServers": { "axle": server } })
    );
    assert_eq!(
        read(dir.path(), ".gemini/settings.json"),
        json!({ "mcpServers": { "axle": server }, "context": { "fileName": ["AGENTS.md", "GEMINI.md"] } })
    );
    assert_eq!(
        read(dir.path(), ".vscode/mcp.json"),
        json!({ "servers": { "axle": { "type": "stdio", "command": "axle", "args": ["mcp"], "cwd": "${workspaceFolder}" } } })
    );
    let written = fs::read_to_string(dir.path().join(".mcp.json")).expect("the file is written");

    let output = setup(dir.path(), &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let shown = stdout(&output);
    assert!(
        shown.contains(".mcp.json already starts Axle's MCP server"),
        "{shown}"
    );
    assert!(
        shown.contains("AGENTS.md already has Axle's guidance"),
        "{shown}"
    );
    assert!(shown.contains("Nothing to change."), "{shown}");
    assert_eq!(
        fs::read_to_string(dir.path().join(".mcp.json")).expect("the file is still there"),
        written
    );
}

fn text(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).expect("the file is written")
}

#[test]
fn writes_guidance_into_agents_md_and_rewrites_only_its_own_part() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "scripts": { "build": "tsc", "lint": "oxlint" } }"#,
        ),
        ("AGENTS.md", "# Working here\n\nUse British spelling.\n"),
    ]);
    let output = setup(dir.path(), &["--agent", "cursor"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Updated AGENTS.md"),
        "{}",
        stdout(&output)
    );
    let written = text(dir.path(), "AGENTS.md");
    assert!(
        written.starts_with("# Working here\n\nUse British spelling.\n\n<!-- Start of Axle's guidance, written by axle setup agents -->\n\n## Axle\n"),
        "{written}"
    );
    assert!(
        written.contains("`axle run build lint --affected`"),
        "{written}"
    );
    assert!(
        written.contains("`axle why miss <package>#<task>`"),
        "{written}"
    );
    assert!(
        written.ends_with("<!-- End of Axle's guidance -->\n"),
        "{written}"
    );
    assert!(
        !dir.path().join(".claude/skills/axle/SKILL.md").exists(),
        "--agent cursor writes no skill"
    );

    let start = written.find("## Axle").expect("the heading");
    let end = written.find("<!-- End").expect("the end");
    let edited = format!(
        "{}## Old guidance\n\n{}\n## More notes\n",
        &written[..start],
        &written[end..]
    );
    fs::write(dir.path().join("AGENTS.md"), edited).expect("written");
    let output = setup(dir.path(), &["--agent", "vscode"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let rewritten = text(dir.path(), "AGENTS.md");
    assert!(!rewritten.contains("Old guidance"), "{rewritten}");
    assert_eq!(rewritten.matches("## Axle").count(), 1, "{rewritten}");
    assert!(rewritten.starts_with("# Working here\n"), "{rewritten}");
    assert!(
        rewritten.ends_with("<!-- End of Axle's guidance -->\n\n## More notes\n"),
        "{rewritten}"
    );
}

#[test]
fn writes_a_skill_for_claude_code_with_the_command_the_repository_installs() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "devDependencies": { "@axle-rs/axle": "^0.1.0" } }"#,
        ),
        ("pnpm-workspace.yaml", "packages: []\n"),
    ]);
    let output = setup(dir.path(), &["--agent", "claude"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let skill = text(dir.path(), ".claude/skills/axle/SKILL.md");
    assert!(
        skill.starts_with("---\nname: axle\ndescription: "),
        "{skill}"
    );
    assert!(
        skill.contains("\n---\n\n<!-- Start of Axle's guidance"),
        "{skill}"
    );
    assert!(
        skill.contains("`pnpm exec axle run build --affected`"),
        "{skill}"
    );
    assert!(!dir.path().join("AGENTS.md").exists(), "{skill}");
}

#[test]
fn makes_gemini_read_agents_md_alongside_its_own_files() {
    let dir = repo(&[
        ("package.json", ROOT),
        (
            ".gemini/settings.json",
            r#"{ "context": { "fileName": "CONTEXT.md" } }"#,
        ),
    ]);
    let output = setup(dir.path(), &["--agent", "gemini"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        read(dir.path(), ".gemini/settings.json")["context"]["fileName"],
        json!(["CONTEXT.md", "AGENTS.md"])
    );

    fs::write(
        dir.path().join(".gemini/settings.json"),
        r#"{ "mcpServers": { "axle": {} }, "context": { "fileName": ["GEMINI.md"] } }"#,
    )
    .expect("written");
    let output = setup(dir.path(), &["--agent", "gemini"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Updated .gemini/settings.json"),
        "{}",
        stdout(&output)
    );
    let settings = read(dir.path(), ".gemini/settings.json");
    assert_eq!(
        settings["context"]["fileName"],
        json!(["GEMINI.md", "AGENTS.md"])
    );
    assert_eq!(settings["mcpServers"]["axle"], json!({}));
}

#[test]
fn refuses_guidance_with_only_one_of_its_markers() {
    let before =
        "# Notes\n\n<!-- Start of Axle's guidance, written by axle setup agents -->\n\nOld\n";
    let dir = repo(&[("package.json", ROOT), ("AGENTS.md", before)]);
    let output = setup(dir.path(), &["--agent", "cursor"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("AGENTS.md has a mistake: it needs both of the lines"),
        "{}",
        stderr(&output)
    );
    assert_eq!(text(dir.path(), "AGENTS.md"), before);
    assert!(!dir.path().join(".cursor/mcp.json").exists());
}

#[test]
fn keeps_everything_else_in_existing_files() {
    let settings = "{\n    // Shared with the team\n    \"servers\": {\n        \"docs\": { \"type\": \"http\", \"url\": \"https://example.com/mcp\" }\n    },\n    \"inputs\": []\n}\n";
    let dir = repo(&[
        ("package.json", ROOT),
        (".vscode/mcp.json", settings),
        (".gemini/settings.json", r#"{ "theme": "dark" }"#),
    ]);
    let output = setup(dir.path(), &["--agent", "vscode"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Updated .vscode/mcp.json"),
        "{}",
        stdout(&output)
    );
    let after = fs::read_to_string(dir.path().join(".vscode/mcp.json")).expect("the file is there");
    assert!(after.contains("// Shared with the team"), "{after}");
    assert!(
        after.contains("\"docs\": { \"type\": \"http\", \"url\": \"https://example.com/mcp\" }"),
        "{after}"
    );
    assert!(after.contains("\"axle\""), "{after}");
    assert!(after.contains("\"inputs\": []"), "{after}");
    assert!(
        !dir.path().join(".mcp.json").exists(),
        "--agent vscode writes only its file"
    );

    let output = setup(dir.path(), &["--agent", "gemini"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let gemini = read(dir.path(), ".gemini/settings.json");
    assert_eq!(gemini["theme"], "dark");
    assert_eq!(gemini["mcpServers"]["axle"]["command"], "axle");
}

#[test]
fn shows_a_diff_with_dry_run_and_writes_nothing() {
    let dir = repo(&[("package.json", ROOT)]);
    let output = setup(dir.path(), &["--dry-run", "--agent", "claude"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let shown = stdout(&output);
    assert!(shown.contains("+++ b/.mcp.json"), "{shown}");
    assert!(
        shown.contains("+    \"axle\": {\n+      \"command\": \"axle\","),
        "{shown}"
    );
    assert!(
        shown.contains("Nothing was written, because of --dry-run."),
        "{shown}"
    );
    assert!(!dir.path().join(".mcp.json").exists());
    assert!(
        shown.contains("+++ b/.claude/skills/axle/SKILL.md"),
        "{shown}"
    );
    assert!(!dir.path().join(".claude").exists());

    let output = setup(dir.path(), &["--dry-run"]);
    let shown = stdout(&output);
    assert!(shown.contains("+++ b/AGENTS.md"), "{shown}");
    assert!(shown.contains("+## Axle"), "{shown}");
    assert!(!dir.path().join("AGENTS.md").exists());
}

#[test]
fn runs_the_repositorys_own_axle_with_node_when_it_installs_it() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "devDependencies": { "@axle-rs/axle": "^0.1.0" } }"#,
        ),
        ("pnpm-workspace.yaml", "packages: []\n"),
    ]);
    let output = setup(dir.path(), &["--agent", "cursor"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        read(dir.path(), ".cursor/mcp.json")["mcpServers"]["axle"],
        json!({ "command": "node", "args": [LAUNCHER, "mcp"] })
    );
}

#[test]
fn runs_yarn_only_for_plug_n_play() {
    let with_axle = r#"{ "name": "root", "private": true, "workspaces": [], "devDependencies": { "@axle-rs/axle": "^0.1.0" } }"#;
    let launcher = |files: &[(&str, &str)]| {
        let dir = repo(files);
        let output = setup(dir.path(), &["--agent", "claude"]);
        assert!(output.status.success(), "{}", stderr(&output));
        read(dir.path(), ".mcp.json")["mcpServers"]["axle"].clone()
    };
    let node = json!({ "command": "node", "args": [LAUNCHER, "mcp"] });
    assert_eq!(
        launcher(&[("package.json", with_axle), ("package-lock.json", "{}")]),
        node
    );
    assert_eq!(
        launcher(&[("package.json", with_axle), ("yarn.lock", "")]),
        node
    );
    assert_eq!(
        launcher(&[
            ("package.json", with_axle),
            ("yarn.lock", ""),
            (".pnp.cjs", "")
        ]),
        json!({ "command": "yarn", "args": ["axle", "mcp"] })
    );
}

#[test]
fn refuses_a_file_it_cannot_add_to() {
    let dir = repo(&[
        ("package.json", ROOT),
        (".mcp.json", r#"{ "mcpServers": [] }"#),
    ]);
    let output = setup(dir.path(), &["--agent", "claude"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains(".mcp.json has a mistake: mcpServers must be an object"),
        "{}",
        stderr(&output)
    );
    assert_eq!(
        fs::read_to_string(dir.path().join(".mcp.json")).expect("the file is still there"),
        r#"{ "mcpServers": [] }"#
    );
}
