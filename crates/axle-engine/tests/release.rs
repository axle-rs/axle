use std::path::Path;

use axle_engine::release::{Choices, Plan, plan, release};
use axle_repository::Workspace;
use axle_test_utils::{TempDir, commit, git, git_repo, read, write};

fn released(name: &str, ignored: &str) -> (TempDir, Workspace, Plan) {
    let manifest = format!(r#"{{ "name": "{name}", "version": "1.0.0" }}"#);
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", ignored),
        ("packages/ui/package.json", &manifest),
    ]);
    write(dir.path(), &[("packages/ui/index.js", "ui")]);
    commit(dir.path(), "feat: add the index");
    let mut workspace = axle_repository::discover(dir.path()).expect("the repository is found");
    let config = axle_engine::repository::configure(
        &mut workspace,
        axle_engine::repository::Plugins::Required,
    )
    .expect("it is configured");
    let plan = plan(&workspace, &config, "2026-01-01", &Choices::default()).expect("a plan");
    (dir, workspace, plan)
}

fn head(root: &Path) -> String {
    git(root, &["rev-parse", "HEAD"])
}

#[test]
fn refuses_a_tag_that_git_would_read_as_an_option_before_changing_anything() {
    let (dir, workspace, plan) = released("-ui", "");
    assert_eq!(plan.tags, ["-ui@1.1.0"]);
    let before = head(dir.path());
    let failed = release(&workspace, &plan).expect_err("the tag is refused");
    assert_eq!(failed.code, "release-failed");
    assert_eq!(failed.message, "-ui@1.1.0 can't be a Git tag");
    assert_eq!(head(dir.path()), before);
    assert!(read(dir.path(), "packages/ui/package.json").contains("1.0.0"));
    assert!(!dir.path().join("packages/ui/CHANGELOG.md").exists());
}

#[test]
fn removes_the_files_it_created_when_the_release_fails() {
    let (dir, workspace, plan) = released("ui", "CHANGELOG.md\n");
    assert_eq!(plan.tags, ["ui@1.1.0"]);
    let before = head(dir.path());
    let failed = release(&workspace, &plan).expect_err("git add refuses an ignored file");
    assert_eq!(failed.code, "release-failed");
    assert_eq!(head(dir.path()), before);
    assert!(read(dir.path(), "packages/ui/package.json").contains("1.0.0"));
    assert!(!dir.path().join("packages/ui/CHANGELOG.md").exists());
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
}

#[test]
fn gives_each_mistake_in_the_release_settings_its_own_code() {
    for (settings, group, code) in [
        (
            "[[release.groups]]\nname = \"a\"\npackages = [\"ui\"]\n\n[[release.groups]]\nname = \"b\"\npackages = [\"u*\"]\n",
            None,
            "package-in-two-release-groups",
        ),
        (
            "[[release.groups]]\nname = \"a\"\npackages = [\"web\"]\n",
            None,
            "release-settings-have-a-mistake",
        ),
        (
            "[release]\ntag = \"{name}\"\n",
            None,
            "release-settings-have-a-mistake",
        ),
        (
            "[[release.groups]]\nname = \"a\"\npackages = [\"ui\"]\n",
            Some("b"),
            "invalid-value",
        ),
    ] {
        let dir = git_repo(&[
            (
                "package.json",
                r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
            ),
            ("axle.toml", settings),
            (
                "packages/ui/package.json",
                r#"{ "name": "ui", "version": "1.0.0" }"#,
            ),
        ]);
        let mut workspace = axle_repository::discover(dir.path()).expect("the repository is found");
        let config = axle_engine::repository::configure(
            &mut workspace,
            axle_engine::repository::Plugins::Required,
        )
        .expect("it is configured");
        let choices = Choices {
            group: group.map(str::to_owned),
            ..Choices::default()
        };
        let failed = plan(&workspace, &config, "2026-01-01", &choices).expect_err(settings);
        assert_eq!(failed.code, code, "{settings}");
    }
}
