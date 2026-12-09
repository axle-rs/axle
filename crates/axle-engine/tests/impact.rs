use std::path::Path;

use axle_engine::impact;
use axle_paths::RelativePath;
use axle_repository::Workspace;
use axle_task_graph::Changed;
use axle_test_utils::{TempDir, repo};

fn fixture() -> (TempDir, Workspace) {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*", "apps/*"] }"#,
        ),
        ("pnpm-lock.yaml", "lockfileVersion: '9.0'\n"),
        ("packages/ui/package.json", r#"{ "name": "@acme/ui" }"#),
        (
            "packages/ui/src/index.ts",
            "export * from './button.js'\nexport * from './card'\n",
        ),
        ("packages/ui/src/button.ts", "export const button = 1\n"),
        ("packages/ui/src/card/index.ts", "export const card = 1\n"),
        (
            "packages/ui/src/card.test.ts",
            "import { card } from './card'\nimport data from './data.json?raw'\n",
        ),
        ("packages/ui/src/data.json", "{}\n"),
        ("packages/ui/README.md", "# ui\n"),
        (
            "apps/web/package.json",
            r#"{ "name": "@acme/web", "dependencies": { "@acme/ui": "*" } }"#,
        ),
        (
            "apps/web/src/home.ts",
            "import { button } from '@acme/ui/button'\n",
        ),
        (
            "apps/web/src/home.test.tsx",
            "import { home } from './home'\n",
        ),
        ("apps/web/src/format.test.ts", "export {}\n"),
        ("apps/docs/package.json", r#"{ "name": "@acme/docs" }"#),
    ]);
    let workspace = axle_repository::discover(dir.path()).expect("the repository is found");
    (dir, workspace)
}

fn changed(files: &[&str]) -> Changed {
    Changed {
        files: files
            .iter()
            .map(|file| RelativePath::new(Path::new(file)))
            .collect(),
        ..Changed::default()
    }
}

fn reaching(workspace: &Workspace, file: &str) -> Vec<String> {
    let found = impact::impact(workspace, changed(&[file]));
    found
        .reaches
        .into_iter()
        .filter(|(_, reached)| reached.iter().any(|path| path.as_str() == file))
        .map(|(path, _)| path)
        .collect()
}

#[test]
fn follows_relative_imports_with_extensions_and_index_files() {
    let (_dir, workspace) = fixture();
    assert_eq!(
        reaching(&workspace, "packages/ui/src/card/index.ts"),
        [
            "apps/web/src/home.test.tsx",
            "apps/web/src/home.ts",
            "packages/ui/src/card.test.ts",
            "packages/ui/src/card/index.ts",
            "packages/ui/src/index.ts",
        ]
    );
    assert!(
        reaching(&workspace, "packages/ui/src/button.ts")
            .contains(&"packages/ui/src/index.ts".to_owned())
    );
    assert_eq!(
        reaching(&workspace, "packages/ui/src/data.json"),
        [
            "apps/web/src/home.test.tsx",
            "apps/web/src/home.ts",
            "packages/ui/src/card.test.ts",
        ]
    );
}

#[test]
fn reaches_across_packages_through_package_imports() {
    let (_dir, workspace) = fixture();
    let reached = reaching(&workspace, "packages/ui/README.md");
    assert_eq!(
        reached,
        ["apps/web/src/home.test.tsx", "apps/web/src/home.ts"]
    );
    assert_eq!(
        reaching(&workspace, "apps/web/src/format.test.ts"),
        ["apps/web/src/format.test.ts"]
    );
}

#[test]
fn notes_changed_files_that_are_gone() {
    let (_dir, workspace) = fixture();
    let found = impact::impact(
        &workspace,
        changed(&["packages/ui/src/old.ts", "packages/ui/src/button.ts"]),
    );
    let missing: Vec<&str> = found.missing.iter().map(RelativePath::as_str).collect();
    assert_eq!(missing, ["packages/ui/src/old.ts"]);
}

#[test]
fn traces_a_file_to_the_change_it_imports() {
    let (_dir, workspace) = fixture();
    let changes = changed(&["packages/ui/src/button.ts"]);
    assert_eq!(
        impact::trace(&workspace, &changes, "apps/web/src/home.test.tsx"),
        Some(vec![
            "apps/web/src/home.test.tsx".to_owned(),
            "apps/web/src/home.ts".to_owned(),
            "@acme/ui".to_owned(),
            "packages/ui/src/button.ts".to_owned(),
        ])
    );
    assert_eq!(
        impact::trace(&workspace, &changes, "apps/web/src/format.test.ts"),
        None
    );
}

#[test]
fn counts_a_watched_lockfile_as_changing_everything() {
    let (_dir, workspace) = fixture();
    let files =
        |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    assert!(impact::watched(&workspace, &files(&["pnpm-lock.yaml"])).everything);
    let watched = impact::watched(&workspace, &files(&["apps/web/src/home.ts"]));
    assert!(!watched.everything);
    assert_eq!(watched.files[0].as_str(), "apps/web/src/home.ts");
}
