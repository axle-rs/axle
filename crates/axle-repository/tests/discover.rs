use std::path::Path;

use axle_repository::{
    Error, IgnoredLockfiles, Kind, PackageManager, Warning, Workspace, discover,
};
use axle_test_utils::{package, repo};

fn found(dir: &Path) -> Workspace {
    discover(dir).expect("the workspace is discovered")
}

fn names(workspace: &Workspace) -> Vec<&str> {
    workspace
        .packages
        .iter()
        .map(|package| package.name.as_str())
        .collect()
}

const NPM_ROOT: &str = r#"{ "workspaces": ["packages/*"] }"#;

#[test]
fn finds_the_root_from_a_nested_folder() {
    let dir = repo(&[
        ("package.json", NPM_ROOT),
        ("packages/a/src/deep/file.js", ""),
        ("packages/a/package.json", &package("a")),
    ]);
    let workspace = found(&dir.path().join("packages/a/src/deep"));
    assert_eq!(workspace.root, dir.path());
    assert_eq!(names(&workspace), ["a"]);
}

#[test]
fn takes_the_outermost_axle_toml_as_the_root_without_a_package_json() {
    let dir = repo(&[
        (".git/HEAD", ""),
        ("axle.toml", ""),
        ("crates/core/axle.toml", ""),
        ("crates/core/src/lib.rs", ""),
    ]);
    let workspace = found(&dir.path().join("crates/core/src"));
    assert_eq!(workspace.root, dir.path());
    assert_eq!(workspace.kind, Kind::SinglePackage);
    assert_eq!(workspace.root_scripts, Vec::<String>::new());
}

#[test]
fn prefers_an_axle_toml_above_a_nested_package_json() {
    let dir = repo(&[
        (".git/HEAD", ""),
        ("axle.toml", ""),
        (
            "package.json",
            r#"{ "name": "root", "scripts": { "build": "" } }"#,
        ),
        ("tools/site/package.json", &package("site")),
    ]);
    let workspace = found(&dir.path().join("tools/site"));
    assert_eq!(workspace.root, dir.path());
    assert_eq!(names(&workspace), ["root"]);
}

#[test]
fn stops_looking_for_axle_toml_at_the_top_of_the_git_repository() {
    let dir = repo(&[
        ("axle.toml", ""),
        ("inner/.git/HEAD", ""),
        ("inner/src/main.go", ""),
    ]);
    assert!(matches!(
        discover(&dir.path().join("inner/src")),
        Err(Error::NoRepository { .. })
    ));
}

#[test]
fn reads_the_package_manager_field_from_the_root() {
    let dir = repo(&[(
        "package.json",
        r#"{ "workspaces": [], "packageManager": "yarn@4.19.0" }"#,
    )]);
    assert_eq!(found(dir.path()).package_manager, PackageManager::Yarn);
}

#[test]
fn warns_about_extra_lockfiles() {
    let dir = repo(&[
        ("package.json", r#"{ "workspaces": [] }"#),
        ("yarn.lock", ""),
        ("package-lock.json", "{}"),
    ]);
    assert_eq!(
        found(dir.path()).warnings,
        [Warning::IgnoredLockfiles(IgnoredLockfiles {
            used: "yarn.lock",
            ignored: vec!["package-lock.json"],
        })]
    );
}

#[test]
fn falls_back_to_npm_for_a_package_json_workspace() {
    let dir = repo(&[("package.json", r#"{ "workspaces": [] }"#)]);
    assert_eq!(found(dir.path()).package_manager, PackageManager::Npm);
}

#[test]
fn falls_back_to_pnpm_for_a_pnpm_workspace() {
    let dir = repo(&[("pnpm-workspace.yaml", "packages: []\n")]);
    assert_eq!(found(dir.path()).package_manager, PackageManager::Pnpm);
}

#[test]
fn reads_the_packages_of_an_aube_workspace() {
    let dir = repo(&[
        ("aube-workspace.yaml", "packages:\n  - packages/*\n"),
        ("packages/a/package.json", r#"{ "name": "a" }"#),
    ]);
    let workspace = found(dir.path());
    assert_eq!(workspace.package_manager, PackageManager::Aube);
    assert_eq!(workspace.packages.len(), 1);
    assert_eq!(workspace.packages[0].name, "a");
}

#[test]
fn reads_the_object_form_of_workspaces() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "workspaces": { "packages": ["packages/*"] } }"#,
        ),
        ("packages/a/package.json", &package("a")),
    ]);
    assert_eq!(names(&found(dir.path())), ["a"]);
}

#[test]
fn reports_two_packages_with_the_same_name() {
    let dir = repo(&[
        ("package.json", NPM_ROOT),
        ("packages/a/package.json", &package("same")),
        ("packages/b/package.json", &package("same")),
    ]);
    let error = discover(dir.path()).expect_err("the names clash");
    assert!(matches!(&error, Error::DuplicateName { name, .. } if name == "same"));
    assert_eq!(error.file().as_deref(), Some("packages/b/package.json"));
    assert!(error.to_string().contains("packages/a/package.json"));
}

#[test]
fn reports_a_package_without_a_name() {
    let dir = repo(&[
        ("package.json", NPM_ROOT),
        ("packages/a/package.json", "{}"),
    ]);
    let error = discover(dir.path()).expect_err("the name is missing");
    assert!(matches!(error, Error::MissingName { .. }));
    assert_eq!(error.file().as_deref(), Some("packages/a/package.json"));
}

#[test]
fn reports_a_broken_package_json_with_its_position() {
    let dir = repo(&[
        ("package.json", NPM_ROOT),
        ("packages/a/package.json", "{\n  \"name\": \"a\",\n"),
    ]);
    let error = discover(dir.path()).expect_err("the JSON is broken");
    assert_eq!(error.file().as_deref(), Some("packages/a/package.json"));
    assert_eq!(error.location(), Some((3, 1)));
    assert!(error.to_string().contains("ends too early"));
}

#[test]
fn reports_a_broken_pnpm_workspace_file_with_its_position() {
    let dir = repo(&[("pnpm-workspace.yaml", "packages:\n  - [oops\n")]);
    let error = discover(dir.path()).expect_err("the YAML is broken");
    assert_eq!(error.file().as_deref(), Some("pnpm-workspace.yaml"));
    assert_eq!(error.location(), Some((2, 5)));
}

#[test]
fn reports_an_invalid_pattern_with_its_file() {
    let dir = repo(&[("pnpm-workspace.yaml", "packages:\n  - 'packages/[a'\n")]);
    let error = discover(dir.path()).expect_err("the pattern is broken");
    assert!(matches!(error, Error::InvalidGlob { .. }));
    assert_eq!(error.file().as_deref(), Some("pnpm-workspace.yaml"));
}

#[test]
fn reports_a_folder_outside_any_workspace() {
    let dir = repo(&[("loose/file.txt", "")]);
    let start = dir.path().join("loose");
    let error = discover(&start).expect_err("there is no workspace");
    assert!(matches!(error, Error::NoRepository { .. }));
    assert_eq!(error.file(), Some(start.display().to_string()));
}

#[test]
fn warns_about_a_pattern_that_matches_nothing() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "workspaces": ["packages/*", "tools/*"] }"#,
        ),
        ("packages/a/package.json", &package("a")),
        (
            "tools/notes.md",
            "Notes
",
        ),
    ]);
    assert_eq!(
        found(dir.path()).warnings,
        [Warning::UnmatchedGlob {
            file: "package.json",
            pattern: "tools/*".to_owned()
        }]
    );
}

#[test]
fn stays_quiet_about_a_pattern_whose_folder_is_not_there_yet() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "workspaces": ["apps/*", "packages/*"] }"#,
        ),
        ("packages/a/package.json", &package("a")),
    ]);
    assert_eq!(found(dir.path()).warnings, []);
}

#[test]
fn stays_quiet_about_a_pattern_whose_folder_holds_projects_in_other_languages() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "workspaces": ["apps/*", "packages/*"] }"#,
        ),
        ("packages/a/package.json", &package("a")),
        ("apps/api/go.mod", "module api\n"),
        ("apps/admin/Admin.csproj", "<Project />\n"),
    ]);
    assert_eq!(found(dir.path()).warnings, []);
}

#[test]
fn stays_quiet_about_patterns_while_the_workspace_has_no_packages_yet() {
    let dir = repo(&[(
        "package.json",
        r#"{ "workspaces": ["apps/*", "packages/*"] }"#,
    )]);
    assert_eq!(found(dir.path()).warnings, []);
}

#[test]
fn lists_workspace_dependencies_from_every_field_once_and_in_order() {
    let dir = repo(&[
        ("package.json", NPM_ROOT),
        (
            "packages/app/package.json",
            r#"{
                "name": "app",
                "scripts": { "test": "", "build": "" },
                "dependencies": { "c": "workspace:*", "react": "^19.0.0" },
                "devDependencies": { "b": "*", "c": "*" },
                "optionalDependencies": { "app": "*" },
                "peerDependencies": { "a": "^1.0.0" }
            }"#,
        ),
        ("packages/a/package.json", &package("a")),
        ("packages/b/package.json", &package("b")),
        ("packages/c/package.json", &package("c")),
    ]);
    let workspace = found(dir.path());
    let app = workspace
        .packages
        .iter()
        .find(|package| package.name == "app")
        .expect("app is found");
    assert_eq!(app.dependencies, ["c", "b", "a"]);
    assert_eq!(app.scripts, ["test", "build"]);
}

#[test]
fn prefers_dev_engines_over_the_package_manager_field() {
    let dir = repo(&[(
        "package.json",
        r#"{ "workspaces": [], "packageManager": "yarn@4.19.0", "devEngines": { "packageManager": { "name": "pnpm", "version": "^12.0.0" } } }"#,
    )]);
    assert_eq!(found(dir.path()).package_manager, PackageManager::Pnpm);
}

#[test]
fn reads_a_list_of_dev_engines() {
    let dir = repo(&[(
        "package.json",
        r#"{ "workspaces": [], "devEngines": { "packageManager": [{ "name": "bun" }, { "name": "npm" }] } }"#,
    )]);
    assert_eq!(found(dir.path()).package_manager, PackageManager::Bun);
}

#[test]
fn treats_an_empty_packages_list_as_no_packages() {
    let dir = repo(&[("pnpm-workspace.yaml", "packages:\n")]);
    let workspace = found(dir.path());
    assert_eq!(names(&workspace), Vec::<&str>::new());
}

#[test]
fn explains_a_workspaces_field_with_the_wrong_shape() {
    let dir = repo(&[("package.json", r#"{ "workspaces": "packages/*" }"#)]);
    let error = discover(dir.path()).expect_err("the shape is wrong");
    assert!(
        error
            .to_string()
            .contains("\"workspaces\" must be a list of folder patterns"),
        "{error}"
    );
}

#[test]
fn explains_a_dev_engines_package_manager_with_the_wrong_shape() {
    let dir = repo(&[(
        "package.json",
        r#"{ "workspaces": [], "devEngines": { "packageManager": "pnpm" } }"#,
    )]);
    let error = discover(dir.path()).expect_err("the shape is wrong");
    assert!(
        error
            .to_string()
            .contains("\"devEngines.packageManager\" must be an object with a \"name\""),
        "{error}"
    );
}

#[test]
fn resolves_parent_folders_in_the_start_path() {
    let dir = repo(&[
        ("package.json", NPM_ROOT),
        ("packages/a/package.json", &package("a")),
        ("packages/b/package.json", &package("b")),
    ]);
    let start = dir.path().join("packages").join("a").join("..").join("b");
    let workspace = found(&start);
    assert_eq!(workspace.root, dir.path());
}

#[cfg(unix)]
#[test]
fn warns_about_a_folder_it_could_not_read() {
    use axle_test_utils::Locked;

    let dir = repo(&[
        ("package.json", r#"{ "workspaces": ["**"] }"#),
        ("packages/a/package.json", &package("a")),
        ("data/db/file", ""),
    ]);
    let Some(locked) = Locked::folder(&dir.path().join("data")) else {
        return;
    };
    let result = discover(dir.path());
    drop(locked);
    let workspace = result.expect("the workspace is discovered");
    assert_eq!(names(&workspace), ["a"]);
    assert!(
        matches!(workspace.warnings.as_slice(), [Warning::UnreadableFolder(unreadable)] if unreadable.folder == "data"),
        "{:?}",
        workspace.warnings
    );
}

#[test]
fn treats_the_nearest_package_json_as_a_single_package() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "app", "scripts": { "build": "" } }"#,
        ),
        ("src/deep/file.js", ""),
    ]);
    let workspace = found(&dir.path().join("src/deep"));
    assert_eq!(workspace.kind, Kind::SinglePackage);
    assert_eq!(workspace.root, dir.path());
    assert_eq!(names(&workspace), ["app"]);
    assert_eq!(workspace.packages[0].path.as_str(), ".");
    assert_eq!(workspace.packages[0].scripts, ["build"]);
}

#[test]
fn names_a_single_package_after_its_folder_when_it_has_no_name() {
    let dir = repo(&[("my-app/package.json", "{}")]);
    assert_eq!(names(&found(&dir.path().join("my-app"))), ["my-app"]);
}

#[test]
fn treats_a_pnpm_workspace_file_without_packages_as_a_single_package() {
    let dir = repo(&[
        ("package.json", &package("app")),
        ("pnpm-workspace.yaml", "allowBuilds:\n  esbuild: true\n"),
    ]);
    let workspace = found(dir.path());
    assert_eq!(workspace.kind, Kind::SinglePackage);
    assert_eq!(workspace.package_manager, PackageManager::Pnpm);
}

#[test]
fn prefers_a_monorepo_further_up_over_the_nearest_package_json() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "workspaces": ["packages/*"], "scripts": { "lint": "" } }"#,
        ),
        ("packages/a/package.json", &package("a")),
        ("tools/package.json", &package("tools")),
    ]);
    let workspace = found(&dir.path().join("tools"));
    assert_eq!(workspace.kind, Kind::Monorepo);
    assert_eq!(workspace.root_scripts, ["lint"]);
    assert_eq!(names(&workspace), ["a"]);
}

#[test]
fn reads_files_that_start_with_a_byte_order_mark() {
    let dir = repo(&[
        ("package.json", "\u{feff}{ \"name\": \"root\" }"),
        ("pnpm-workspace.yaml", "\u{feff}packages:\n  - packages/*\n"),
        ("packages/a/package.json", "\u{feff}{ \"name\": \"a\" }"),
    ]);
    assert_eq!(names(&found(dir.path())), ["a"]);
}

#[test]
fn explains_values_with_the_wrong_shape() {
    let object = "the value must be an object";
    let text = "the value must be text in quotes";
    let file = "the file must hold an object";
    for (manifest, message) in [
        (r#"{ "dependencies": [] }"#, object),
        (r#"{ "scripts": "build" }"#, object),
        (r#"{ "peerDependencies": null }"#, object),
        (r#"{ "devEngines": 5 }"#, object),
        (r#"{ "name": 5 }"#, text),
        (r#"{ "packageManager": {} }"#, text),
        ("[]", file),
        ("null", file),
    ] {
        let dir = repo(&[("package.json", manifest)]);
        let error = discover(dir.path()).expect_err("the shape is wrong");
        assert!(error.to_string().contains(message), "{manifest}: {error}");
    }
}

#[test]
fn explains_a_pnpm_workspace_with_the_wrong_shape() {
    let list = "\"packages\" must be a list of folder patterns";
    let file = "the file must hold settings with names";
    for (settings, message) in [
        ("packages: 5", list),
        ("packages:\n  - packages/*\n  - a: b", list),
        ("- packages/*", file),
        ("packages/*", file),
    ] {
        let dir = repo(&[("package.json", "{}"), ("pnpm-workspace.yaml", settings)]);
        let error = discover(dir.path()).expect_err("the shape is wrong");
        assert!(error.to_string().contains(message), "{settings}: {error}");
    }
}

#[test]
fn keeps_the_version_ranges_a_package_asks_for() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "workspaces": ["packages/*"], "devDependencies": { "typescript": "^6.0.0" } }"#,
        ),
        (
            "packages/a/package.json",
            r#"{ "name": "a", "dependencies": { "is-odd": "^3.0.0" }, "devDependencies": { "b": "*" }, "peerDependencies": { "react": "^19" } }"#,
        ),
        ("packages/b/package.json", &package("b")),
    ]);
    let workspace = found(dir.path());
    let owned = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, range)| ((*name).to_owned(), (*range).to_owned()))
            .collect()
    };
    assert_eq!(workspace.root_ranges, owned(&[("typescript", "^6.0.0")]));
    assert_eq!(
        workspace.packages[0].ranges,
        owned(&[("is-odd", "^3.0.0"), ("b", "*")])
    );
}
