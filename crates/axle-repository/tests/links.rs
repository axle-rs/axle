use axle_repository::{Error, Links, Package, PackageKind, RelativePath, Workspace, discover};
use axle_test_utils::{TempDir, package, repo};

fn monorepo() -> (TempDir, Workspace) {
    let dir = repo(&[
        ("package.json", r#"{ "workspaces": ["packages/*"] }"#),
        (
            "packages/app/package.json",
            r#"{ "name": "app", "dependencies": { "ui": "*" } }"#,
        ),
        ("packages/ui/package.json", &package("ui")),
        ("packages/api/package.json", &package("api")),
    ]);
    let workspace = discover(dir.path()).expect("the workspace is discovered");
    (dir, workspace)
}

fn named<'a>(workspace: &'a Workspace, name: &str) -> &'a Package {
    workspace
        .packages
        .iter()
        .find(|package| package.name == name)
        .expect("the package exists")
}

fn links(dependencies: &[&str]) -> Links {
    Links {
        file: "packages/app/axle.toml".to_owned(),
        tags: vec!["scope:web".to_owned()],
        dependencies: dependencies.iter().map(|&name| name.to_owned()).collect(),
    }
}

fn project(name: &str, folder: &str) -> Package {
    Package {
        name: name.to_owned(),
        path: RelativePath::new(folder.as_ref()),
        kind: PackageKind::Project,
        scripts: Vec::new(),
        dependencies: Vec::new(),
        tags: Vec::new(),
        ranges: Vec::new(),
        resolved: Vec::new(),
        plugin: None,
    }
}

#[test]
fn adds_and_removes_dependencies_and_sets_tags() {
    let (_dir, mut workspace) = monorepo();
    workspace
        .link(|package| (package.name == "app").then(|| links(&["api", "!ui", "app"])))
        .expect("every name exists");
    let app = named(&workspace, "app");
    assert_eq!(app.dependencies, ["api"]);
    assert_eq!(app.tags, ["scope:web"]);
    assert_eq!(named(&workspace, "ui").tags, Vec::<String>::new());
}

#[test]
fn adds_a_dependency_only_once() {
    let (_dir, mut workspace) = monorepo();
    workspace
        .link(|package| (package.name == "app").then(|| links(&["ui", "ui"])))
        .expect("every name exists");
    assert_eq!(named(&workspace, "app").dependencies, ["ui"]);
}

#[test]
fn names_the_closest_package_for_an_unknown_dependency() {
    let (_dir, mut workspace) = monorepo();
    let error = workspace
        .link(|package| (package.name == "app").then(|| links(&["!apu"])))
        .expect_err("apu doesn't exist");
    assert!(
        matches!(&error, Error::UnknownDependency { name, closest: Some(closest), .. } if name == "apu" && closest == "api"),
        "{error:?}"
    );
    assert_eq!(error.file().as_deref(), Some("packages/app/axle.toml"));
}

#[test]
fn adds_projects_with_names_of_their_own() {
    let (_dir, mut workspace) = monorepo();
    workspace
        .add_projects(vec![project("docs", "docs")])
        .expect("the name is new");
    assert_eq!(named(&workspace, "docs").file(), "docs/axle.toml");
}

#[test]
fn refuses_a_project_named_like_a_package() {
    let (_dir, mut workspace) = monorepo();
    let error = workspace
        .add_projects(vec![project("ui", "services/ui")])
        .expect_err("the name is taken");
    assert_eq!(
        error.to_string(),
        "two projects are both named ui: packages/ui/package.json and services/ui/axle.toml"
    );
}

#[test]
fn finds_the_package_that_owns_a_file() {
    let (_dir, workspace) = monorepo();
    let folders = workspace.folders();
    let owner = |file: &str| {
        folders
            .owner(file)
            .map(|at| workspace.packages[at].name.as_str())
    };
    assert_eq!(owner("packages/ui/src/button.ts"), Some("ui"));
    assert_eq!(owner("packages/ui/package.json"), Some("ui"));
    assert_eq!(owner("packages/uikit/index.ts"), None);
    assert_eq!(owner("README.md"), None);
}
