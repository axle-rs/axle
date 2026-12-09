use std::fs;

use axle_test_utils::{TempDir, axle, git, git_identity, git_repo, stderr, stdout, write};

const ROOT: &str = r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#;

fn billing() -> TempDir {
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "billing", "scripts": { "build": "echo" } }"#,
        ),
        ("src/index.js", "export const cents = 1\n"),
    ]);
    write(
        dir.path(),
        &[("src/index.js", "export const cents = 100\n")],
    );
    axle_test_utils::commit(dir.path(), "Charge in cents");
    dir
}

#[test]
fn brings_a_repository_in_with_its_history() {
    let source = billing();
    let dir = git_repo(&[
        ("package.json", ROOT),
        (".gitignore", ".gitconfig-for-tests\n"),
    ]);
    let env = git_identity(dir.path());
    let env: Vec<(&str, &str)> = env
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let from = source.path().display().to_string();
    let output = axle!(dir.path(), &["import", &from, "packages/billing"], &env);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Run npm install to link its packages into the workspace."),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("packages/billing/src/index.js")).expect("the file"),
        "export const cents = 100\n"
    );
    let history = git(dir.path(), &["log", "--format=%s"]);
    assert!(history.starts_with("Import "), "{history}");
    assert!(history.contains("Charge in cents\n"), "{history}");
    assert!(history.contains("start\n"), "{history}");
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
    let output = axle!(dir.path(), &["list"]);
    assert!(stdout(&output).contains("billing"), "{}", stdout(&output));
}

#[test]
fn refuses_a_dirty_tree_or_a_folder_that_exists() {
    let source = billing();
    let from = source.path().display().to_string();
    let dir = git_repo(&[
        ("package.json", ROOT),
        ("packages/billing/README.md", "mine\n"),
    ]);
    let output = axle!(dir.path(), &["import", &from, "packages/billing"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("packages/billing is already there"),
        "{}",
        stderr(&output)
    );

    write(dir.path(), &[("package.json", "{}")]);
    let output = axle!(dir.path(), &["import", &from, "services/billing"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("the repository has changes that aren't committed"),
        "{}",
        stderr(&output)
    );
    let output = axle!(
        dir.path(),
        &["import", "--", "--upload-pack=evil", "services/billing"]
    );
    assert!(
        stderr(&output).contains("isn't a repository Axle can import"),
        "{}",
        stderr(&output)
    );
    let output = axle!(dir.path(), &["import", &from, "../outside"]);
    assert!(
        stderr(&output).contains("isn't a folder inside the repository"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn imports_into_a_workspace_inside_a_larger_repository() {
    let source = billing();
    let dir = git_repo(&[
        ("shop/package.json", ROOT),
        (".gitignore", ".gitconfig-for-tests\n"),
    ]);
    let env = git_identity(dir.path());
    let env: Vec<(&str, &str)> = env
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let output = axle!(
        &dir.path().join("shop"),
        &[
            "import",
            &source.path().display().to_string(),
            "packages/billing"
        ],
        &env
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        dir.path()
            .join("shop/packages/billing/src/index.js")
            .is_file()
    );
    assert!(!dir.path().join("packages").exists());
    assert_eq!(
        axle_engine::import::shown("https://me:secret@example.com/acme/billing.git"),
        "https://example.com/acme/billing.git"
    );
}

#[test]
fn refuses_a_branch_git_would_read_as_something_else() {
    let source = billing();
    let from = source.path().display().to_string();
    let dir = git_repo(&[("package.json", ROOT)]);
    for branch in ["+main:refs/heads/main", "refs/heads/*", "main:x"] {
        let output = axle!(
            dir.path(),
            &["import", &from, "packages/billing", "--branch", branch]
        );
        assert_eq!(output.status.code(), Some(1), "{branch}");
        assert!(
            stderr(&output).contains("isn't a repository Axle can import"),
            "{}",
            stderr(&output)
        );
    }
    assert_eq!(git(dir.path(), &["branch", "--list"]).trim(), "* main");
}
