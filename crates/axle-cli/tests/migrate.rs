use std::fs;

use axle_test_utils::{TempDir, axle, plugin, repo, stderr, stdout};

const ROOT: &str = r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#;

#[test]
fn renames_the_root_keys_in_the_file_and_its_presets() {
    let dir = repo(&[
        ("package.json", ROOT),
        ("packages/web/package.json", r#"{ "name": "web" }"#),
        (
            "axle.toml",
            "extends = [\"./tools/axle/base.toml\"]\n\n# Read by every build\nenv = [\"API_URL\"]\npassThroughEnv = [\"AWS_PROFILE\"]\n\n[tasks.build]\nenv = [\"SENTRY_RELEASE\"]\n",
        ),
        ("tools/axle/base.toml", "env = [\"CI\"]\n"),
    ]);
    let output = axle!(dir.path(), &["list"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains(
            "axle.toml sets env at line 4, column 7, which is now called globalEnv at the root"
        ),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("Run axle migrate"),
        "{}",
        stderr(&output)
    );

    let output = axle!(dir.path(), &["migrate", "--check"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("these files need migrating: axle.toml, tools/axle/base.toml"),
        "{}",
        stderr(&output)
    );

    let output = axle!(dir.path(), &["migrate"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Updated axle.toml\nUpdated tools/axle/base.toml\n\naxle.toml: env at the root is now globalEnv\naxle.toml: passThroughEnv at the root is now globalPassThroughEnv\ntools/axle/base.toml: env at the root is now globalEnv\n"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("axle.toml")).expect("axle.toml"),
        "extends = [\"./tools/axle/base.toml\"]\n\n# Read by every build\nglobalEnv = [\"API_URL\"]\nglobalPassThroughEnv = [\"AWS_PROFILE\"]\n\n[tasks.build]\nenv = [\"SENTRY_RELEASE\"]\n"
    );
    let output = axle!(dir.path(), &["list"]);
    assert!(output.status.success(), "{}", stderr(&output));

    let output = axle!(dir.path(), &["migrate"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Nothing to migrate: the settings are up to date.\n"
    );
}

#[test]
fn migrates_a_plugins_settings() {
    let source = plugin("renames").display().to_string().replace('\\', "/");
    let dir = repo(&[
        ("package.json", ROOT),
        (
            "axle.toml",
            &format!("[plugins.renames]\nsource = \"{source}\"\npython = \"3.13\"\nuv = true\n"),
        ),
    ]);
    let output = axle!(dir.path(), &["migrate", "--dry-run"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("-python = \"3.13\"\n uv = true\n+version = \"3.13\""),
        "{}",
        stdout(&output)
    );
    assert!(
        stdout(&output).contains("axle.toml: plugin renames: python is now version"),
        "{}",
        stdout(&output)
    );

    let output = axle!(dir.path(), &["migrate"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        fs::read_to_string(dir.path().join("axle.toml")).expect("axle.toml"),
        format!("[plugins.renames]\nsource = \"{source}\"\nuv = true\nversion = \"3.13\"\n")
    );
    let output = axle!(dir.path(), &["migrate", "--check"]);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn refuses_both_names_at_once() {
    let dir = repo(&[
        ("package.json", ROOT),
        ("axle.toml", "env = [\"A\"]\nglobalEnv = [\"B\"]\n"),
    ]);
    let output = axle!(dir.path(), &["migrate"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output)
            .contains("axle.toml has a mistake: it has both env and globalEnv at the root"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn finds_presets_as_axle_reads_them() {
    let dir = repo(&[
        ("package.json", ROOT),
        ("axle.toml", "extends = [\".axle/base.toml\"]\n"),
        (".axle/base.toml", "extends = [\"../shared/axle.toml\"]\n"),
        ("shared/axle.toml", "passThroughEnv = [\"HOME\"]\n"),
    ]);
    let output = axle!(dir.path(), &["migrate"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        fs::read_to_string(dir.path().join("shared/axle.toml")).expect("the preset"),
        "globalPassThroughEnv = [\"HOME\"]\n"
    );
    let output = axle!(dir.path(), &["list"]);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[cfg(unix)]
#[test]
fn migrates_a_preset_the_workspace_links_into_node_modules() {
    let dir = repo(&[
        ("package.json", ROOT),
        ("axle.toml", "extends = [\"@acme/preset\"]\n"),
        (
            "packages/preset/package.json",
            r#"{ "name": "@acme/preset" }"#,
        ),
        ("packages/preset/axle.toml", "env = [\"CI\"]\n"),
    ]);
    fs::create_dir_all(dir.path().join("node_modules/@acme")).expect("the folder");
    std::os::unix::fs::symlink(
        dir.path().join("packages/preset"),
        dir.path().join("node_modules/@acme/preset"),
    )
    .expect("the link");
    let output = axle!(dir.path(), &["list"]);
    assert!(
        stderr(&output).contains("Run axle migrate to update packages/preset/axle.toml"),
        "{}",
        stderr(&output)
    );
    let output = axle!(dir.path(), &["migrate"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        fs::read_to_string(dir.path().join("packages/preset/axle.toml")).expect("the preset"),
        "globalEnv = [\"CI\"]\n"
    );
}

fn upgrading(entries: &str) -> TempDir {
    let source = plugin("upgrades").display().to_string().replace('\\', "/");
    let plugins = entries
        .split(' ')
        .map(|name| format!("[plugins.{name}]\nsource = \"{source}\"\n"))
        .collect::<Vec<_>>()
        .concat();
    repo(&[
        ("package.json", ROOT),
        ("axle.toml", &plugins),
        (
            "packages/app/package.json",
            "{\n  \"name\": \"app\",\n  \"dependencies\": {\n    \"tool\": \"^1.4.0\"\n  }\n}\n",
        ),
        ("packages/app/index.js", "start(config)\n"),
        (
            "packages/done/package.json",
            r#"{"name": "done", "dependencies": {"tool": "^2.1.0"}}"#,
        ),
    ])
}

#[test]
fn upgrades_the_tools_that_plugins_know_about() {
    let dir = upgrading("upgrades");
    let output = axle!(dir.path(), &["migrate"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Nothing to migrate: the settings are up to date.\n"
    );

    let output = axle!(dir.path(), &["migrate", "--upgrade", "--check"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains(
            "these files need migrating: packages/app/index.js, packages/app/package.json"
        ),
        "{}",
        stderr(&output)
    );

    let output = axle!(dir.path(), &["migrate", "--upgrade", "--dry-run"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let shown = stdout(&output);
    assert!(shown.contains("-start(config)\n+run(config)"), "{shown}");
    assert!(
        shown.contains("-    \"tool\": \"^1.4.0\"\n+    \"tool\": \"^2.0.0\""),
        "{shown}"
    );
    assert!(
        shown.contains("plugin upgrades: app: tool ^1.4.0 is now ^2.0.0"),
        "{shown}"
    );
    assert!(
        shown.contains("plugin upgrades: app: start() is now run()"),
        "{shown}"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("packages/app/index.js")).expect("index.js"),
        "start(config)\n"
    );

    let output = axle!(dir.path(), &["migrate", "--upgrade"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Install the dependencies again"),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("packages/app/index.js")).expect("index.js"),
        "run(config)\n"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("packages/app/package.json")).expect("package.json"),
        "{\n  \"name\": \"app\",\n  \"dependencies\": {\n    \"tool\": \"^2.0.0\"\n  }\n}\n"
    );

    let output = axle!(dir.path(), &["migrate", "--upgrade", "--check"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Nothing to migrate: the settings and the tools the plugins upgrade are up to date.\n"
    );
}

#[test]
fn says_when_no_plugin_upgrades_anything() {
    let dir = repo(&[("package.json", ROOT)]);
    let output = axle!(dir.path(), &["migrate", "--upgrade"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("no plugin in axle.toml upgrades anything"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn refuses_two_plugins_that_upgrade_the_same_file() {
    let dir = upgrading("upgrades other");
    let output = axle!(dir.path(), &["migrate", "--upgrade"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("the plugins other and upgrades both upgrade packages/app/"),
        "{}",
        stderr(&output)
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("packages/app/index.js")).expect("index.js"),
        "start(config)\n"
    );
}
