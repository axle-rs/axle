use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use axle_config::Config;
use axle_paths::RelativePath;
use axle_repository::{Kind, Package, PackageKind, PackageManager, Workspace};
use axle_task_graph::{All, Changed, Impact, Plan, Request, Selection};
use axle_test_utils::repo;

fn workspace() -> Workspace {
    let package = |name: &str, dependencies: &[&str]| Package {
        name: name.to_owned(),
        path: RelativePath::new(&Path::new("packages").join(name)),
        kind: PackageKind::Package,
        scripts: vec!["test".to_owned(), "lint".to_owned()],
        dependencies: dependencies.iter().map(|name| (*name).to_owned()).collect(),
        tags: Vec::new(),
        ranges: Vec::new(),
        resolved: Vec::new(),
        plugin: None,
    };
    Workspace {
        root: "/repo".into(),
        kind: Kind::Monorepo,
        root_scripts: vec!["test".to_owned()],
        root_ranges: Vec::new(),
        package_manager: PackageManager::Pnpm,
        packages: vec![
            package("ui", &[]),
            package("web", &["ui"]),
            package("docs", &[]),
        ],
        plugin_lockfiles: Vec::new(),
        patterns: Vec::new(),
        warnings: Vec::new(),
    }
}

fn path(file: &str) -> RelativePath {
    RelativePath::new(Path::new(file))
}

fn impact(changed: &[&str], reaches: &[(&str, &[&str])]) -> Impact {
    Impact {
        changed: Changed {
            files: changed.iter().map(|file| path(file)).collect(),
            ..Changed::default()
        },
        reaches: reaches
            .iter()
            .map(|(file, reached)| {
                (
                    (*file).to_owned(),
                    reached.iter().map(|file| path(file)).collect(),
                )
            })
            .collect::<BTreeMap<String, BTreeSet<RelativePath>>>(),
        missing: BTreeSet::new(),
    }
}

fn button() -> Impact {
    impact(
        &["packages/ui/src/button.ts"],
        &[
            ("packages/ui/src/button.ts", &["packages/ui/src/button.ts"]),
            (
                "packages/ui/src/button.test.ts",
                &["packages/ui/src/button.ts"],
            ),
            ("packages/web/src/home.ts", &["packages/ui/src/button.ts"]),
            (
                "packages/web/src/home.test.tsx",
                &["packages/ui/src/button.ts"],
            ),
        ],
    )
}

fn config(toml: &str) -> Config {
    let dir = repo(&[("axle.toml", toml)]);
    let root = axle_config::read_root(dir.path()).expect("the root file is read");
    axle_config::read_projects(dir.path(), root, &[]).expect("the files are read")
}

fn planned(toml: &str, task: &str, impact: Option<Impact>) -> Plan {
    let request = Request {
        tasks: vec![task.to_owned()],
        impact: impact.map(Arc::new),
        ..Request::default()
    };
    axle_task_graph::plan(&workspace(), &config(toml), &request).expect("the plan is made")
}

fn arguments(plan: &Plan, task: &str) -> Vec<String> {
    plan.tasks
        .iter()
        .find(|found| found.id.to_string() == task)
        .map(|found| found.config.arguments().to_vec())
        .expect("the task is planned")
}

fn selection<'a>(plan: &'a Plan, task: &str) -> Option<&'a Selection> {
    plan.tasks
        .iter()
        .find(|found| found.id.to_string() == task)
        .and_then(|found| found.selection.as_ref())
}

const TESTS: &str = "[tasks.test]\narguments = [\"--run\", \"{testFiles}\"]\n";
const RELATED: &str =
    "[tasks.test]\narguments = [\"related\", \"{changedFiles}\"]\nfallbackArguments = [\"run\"]\n";

#[test]
fn passes_each_task_the_test_files_a_change_reaches_in_its_package() {
    let plan = planned(TESTS, "test", Some(button()));
    assert_eq!(arguments(&plan, "ui#test"), ["--run", "src/button.test.ts"]);
    assert_eq!(arguments(&plan, "web#test"), ["--run", "src/home.test.tsx"]);
    let Some(Selection::Files { tests, changed, .. }) = selection(&plan, "web#test") else {
        panic!("web#test has a list of files");
    };
    assert_eq!(tests[0].file, path("packages/web/src/home.test.tsx"));
    assert_eq!(tests[0].reaches, [path("packages/ui/src/button.ts")]);
    assert_eq!(changed, &[path("packages/ui/src/button.ts")]);
}

#[test]
fn passes_changed_files_as_paths_from_the_package_folder() {
    let plan = planned(RELATED, "test", Some(button()));
    assert_eq!(arguments(&plan, "ui#test"), ["related", "src/button.ts"]);
    assert_eq!(
        arguments(&plan, "web#test"),
        ["related", "../ui/src/button.ts"]
    );
}

#[test]
fn runs_every_test_without_a_comparison() {
    let plan = planned(TESTS, "test", None);
    assert_eq!(arguments(&plan, "ui#test"), ["--run"]);
    assert_eq!(
        selection(&plan, "ui#test"),
        Some(&Selection::All(All::NotCompared))
    );
    let plan = planned(RELATED, "test", None);
    assert_eq!(arguments(&plan, "ui#test"), ["run"]);
}

#[test]
fn runs_every_test_when_a_changed_file_reaches_no_test() {
    let readme = impact(
        &["packages/ui/src/button.ts", "packages/ui/README.md"],
        &[(
            "packages/ui/src/button.test.ts",
            &["packages/ui/src/button.ts"],
        )],
    );
    let plan = planned(RELATED, "test", Some(readme));
    assert_eq!(arguments(&plan, "ui#test"), ["run"]);
    assert_eq!(
        selection(&plan, "ui#test"),
        Some(&Selection::All(All::Untraced(path(
            "packages/ui/README.md"
        ))))
    );
}

#[test]
fn runs_every_test_when_the_lockfile_or_a_root_file_changed() {
    let mut locked = button();
    locked.changed.lockfile = vec![0];
    let plan = planned(TESTS, "test", Some(locked));
    assert_eq!(
        selection(&plan, "web#test"),
        Some(&Selection::All(All::Lockfile))
    );
    assert_eq!(arguments(&plan, "web#test"), ["--run"]);
    let plan = planned(TESTS, "test", Some(impact(&["tsconfig.json"], &[])));
    assert_eq!(
        selection(&plan, "ui#test"),
        Some(&Selection::All(All::Everything))
    );
    let plan = planned(
        &format!("globalInputs = [\"tsconfig.json\"]\n{TESTS}"),
        "test",
        Some(impact(&["README.md"], &[])),
    );
    assert_eq!(
        selection(&plan, "ui#test"),
        Some(&Selection::All(All::NothingRead))
    );
}

#[test]
fn runs_every_test_of_a_task_that_reads_none_of_the_changed_files() {
    let plan = planned(TESTS, "test", Some(button()));
    assert_eq!(
        selection(&plan, "docs#test"),
        Some(&Selection::All(All::NothingRead))
    );
    let plan = planned(
        &format!("{TESTS}inputs = [\"src/**\"]\n"),
        "test",
        Some(button()),
    );
    assert_eq!(
        selection(&plan, "web#test"),
        Some(&Selection::All(All::NothingRead))
    );
}

#[test]
fn runs_every_test_of_a_root_task() {
    let plan = planned(TESTS, "//#test", Some(button()));
    assert_eq!(
        selection(&plan, "//#test"),
        Some(&Selection::All(All::Root))
    );
}

#[test]
fn falls_back_when_the_list_would_not_fit_on_a_command_line() {
    let changed = "packages/ui/src/button.ts";
    let only = [changed];
    let names: Vec<String> = (0..300)
        .map(|number| {
            format!("packages/ui/src/a-rather-long-folder-name/test-number-{number}.test.ts")
        })
        .collect();
    let reaches: Vec<(&str, &[&str])> = names
        .iter()
        .map(|name| (name.as_str(), &only[..]))
        .collect();
    let plan = planned(TESTS, "test", Some(impact(&[changed], &reaches)));
    assert_eq!(
        selection(&plan, "ui#test"),
        Some(&Selection::All(All::TooLong(300)))
    );
    assert_eq!(arguments(&plan, "ui#test"), ["--run"]);
}

#[test]
fn falls_back_when_a_deleted_file_would_be_passed_to_the_runner() {
    let mut deleted = button();
    deleted.missing.insert(path("packages/ui/src/button.ts"));
    let plan = planned(RELATED, "test", Some(deleted.clone()));
    assert_eq!(
        selection(&plan, "ui#test"),
        Some(&Selection::All(All::Deleted(path(
            "packages/ui/src/button.ts"
        ))))
    );
    let plan = planned(TESTS, "test", Some(deleted));
    assert_eq!(arguments(&plan, "ui#test"), ["--run", "src/button.test.ts"]);
}

#[test]
fn recognises_test_files_by_the_task_patterns() {
    let plan = planned(
        &format!("{TESTS}testFiles = [\"src/**/*.ts\", \"!src/**/*.test.ts\"]\n"),
        "test",
        Some(impact(
            &["packages/ui/src/button.ts"],
            &[
                ("packages/ui/src/button.ts", &["packages/ui/src/button.ts"]),
                (
                    "packages/ui/src/button.test.ts",
                    &["packages/ui/src/button.ts"],
                ),
            ],
        )),
    );
    assert_eq!(arguments(&plan, "ui#test"), ["--run", "src/button.ts"]);
}

#[test]
fn selects_only_for_tasks_that_name_files_unless_asked_for_every_task() {
    let plan = planned(TESTS, "lint", Some(button()));
    assert_eq!(selection(&plan, "ui#lint"), None);
    let request = Request {
        tasks: vec!["lint".to_owned()],
        impact: Some(Arc::new(button())),
        ..Request::default()
    };
    let plan = axle_task_graph::plan_tests(&workspace(), &config(TESTS), &request)
        .expect("the plan is made");
    assert!(matches!(
        selection(&plan, "web#lint"),
        Some(Selection::Files { .. })
    ));
}
