use std::path::Path;

use axle_paths::RelativePath;
use axle_repository::{Kind, Package, PackageKind, PackageManager, Workspace};
use std::collections::HashMap;

use axle_config::Config;
use axle_task_graph::{
    Changed, Error, Plan, Range, Reason, Request, TaskKind, Warning, affected, ranges,
};
use axle_test_utils::repo;

fn plan(workspace: &Workspace, request: &Request) -> Result<Plan, Error> {
    axle_task_graph::plan(workspace, &Config::default(), request)
}

fn configured(
    workspace: &Workspace,
    files: &[(&str, &str)],
    request: &Request,
) -> Result<Plan, Error> {
    let dir = repo(files);
    let folders: Vec<&str> = workspace
        .packages
        .iter()
        .map(|package| package.path.as_str())
        .collect();
    let root = axle_config::read_root(dir.path()).expect("the root file is read");
    let config =
        axle_config::read_projects(dir.path(), root, &folders).expect("the files are read");
    axle_task_graph::plan(workspace, &config, request)
}

fn workspace(packages: &[(&str, &[&str], &[&str])]) -> Workspace {
    let owned = |items: &[&str]| items.iter().map(|&item| item.to_owned()).collect();
    Workspace {
        root: "/repo".into(),
        kind: Kind::Monorepo,
        root_scripts: vec!["lint".to_owned(), "build".to_owned()],
        root_ranges: Vec::new(),
        package_manager: PackageManager::Pnpm,
        packages: packages
            .iter()
            .map(|(name, scripts, dependencies)| Package {
                name: (*name).to_owned(),
                path: RelativePath::new(&Path::new("packages").join(name)),
                kind: PackageKind::Package,
                scripts: owned(scripts),
                dependencies: owned(dependencies),
                tags: Vec::new(),
                ranges: Vec::new(),
                resolved: Vec::new(),
                plugin: None,
            })
            .collect(),
        plugin_lockfiles: Vec::new(),
        patterns: Vec::new(),
        warnings: Vec::new(),
    }
}

fn diamond() -> Workspace {
    workspace(&[
        ("core", &["build", "test"], &[]),
        ("left", &["build"], &["core"]),
        ("right", &["build"], &["core"]),
        ("web", &["build", "dev", "test"], &["left", "right"]),
        ("docs", &["build", "dev"], &[]),
    ])
}

fn request(tasks: &[&str], filters: &[&str], only: bool) -> Request {
    let owned = |items: &[&str]| items.iter().map(|&item| item.to_owned()).collect();
    Request {
        tasks: owned(tasks),
        filters: owned(filters),
        only,
        ..Request::default()
    }
}

fn names(plan: &Plan) -> Vec<String> {
    plan.tasks.iter().map(|task| task.id.to_string()).collect()
}

fn run(workspace: &Workspace, tasks: &[&str], filters: &[&str]) -> Vec<String> {
    names(&plan(workspace, &request(tasks, filters, false)).expect("the plan is made"))
}

fn waits_for(plan: &Plan, name: &str) -> Vec<String> {
    let task = plan
        .tasks
        .iter()
        .find(|task| task.id.to_string() == name)
        .expect("the task is planned");
    plan.names_before(task)
}

#[test]
fn runs_dependencies_first() {
    let workspace = diamond();
    let plan = plan(&workspace, &request(&["build"], &[], false)).expect("the plan is made");
    assert_eq!(
        names(&plan),
        [
            "core#build",
            "docs#build",
            "left#build",
            "right#build",
            "web#build"
        ]
    );
    assert_eq!(waits_for(&plan, "web#build"), ["left#build", "right#build"]);
    assert_eq!(waits_for(&plan, "left#build"), ["core#build"]);
    assert_eq!(waits_for(&plan, "core#build"), Vec::<String>::new());
}

#[test]
fn passes_through_packages_without_the_script() {
    let workspace = diamond();
    let plan = plan(&workspace, &request(&["test"], &[], false)).expect("the plan is made");
    assert_eq!(names(&plan), ["core#test", "web#test"]);
    assert_eq!(waits_for(&plan, "web#test"), ["core#test"]);
}

#[test]
fn keeps_different_tasks_independent() {
    let workspace = diamond();
    let plan = plan(&workspace, &request(&["test", "build"], &[], false)).expect("a plan");
    assert_eq!(waits_for(&plan, "web#test"), ["core#test"]);
    assert_eq!(plan.tasks.len(), 7);
}

#[test]
fn runs_one_package_with_its_dependencies() {
    assert_eq!(
        run(&diamond(), &["left#build"], &[]),
        ["core#build", "left#build"]
    );
}

#[test]
fn runs_only_the_named_tasks_but_keeps_their_order() {
    let workspace = diamond();
    let only = plan(
        &workspace,
        &request(&["web#build", "core#build"], &[], true),
    )
    .expect("a plan");
    assert_eq!(names(&only), ["core#build", "web#build"]);
    assert_eq!(waits_for(&only, "web#build"), ["core#build"]);
}

#[test]
fn keeps_some_tasks_and_the_order_between_them() {
    let workspace = diamond();
    let plan = plan(&workspace, &request(&["build"], &[], false)).expect("a plan");
    let kept = plan.keep(&[true, false, false, true, true]);
    assert_eq!(names(&kept), ["core#build", "right#build", "web#build"]);
    assert_eq!(waits_for(&kept, "web#build"), ["right#build"]);
    assert_eq!(waits_for(&kept, "right#build"), ["core#build"]);
}

#[test]
fn marks_the_tasks_that_were_named() {
    let workspace = diamond();
    let plan = plan(&workspace, &request(&["left#build"], &[], false)).expect("a plan");
    let requested: Vec<bool> = plan.tasks.iter().map(|task| task.requested).collect();
    assert_eq!(requested, [false, true]);
}

#[test]
fn runs_a_root_script_by_name() {
    let workspace = diamond();
    let plan = plan(&workspace, &request(&["//#lint"], &[], false)).expect("a plan");
    assert_eq!(names(&plan), ["//#lint"]);
    assert_eq!(plan.tasks[0].folder.as_str(), ".");
}

#[test]
fn starts_long_running_scripts_without_waiting() {
    let workspace = workspace(&[("ui", &["dev"], &[]), ("web", &["dev"], &["ui"])]);
    let plan = plan(&workspace, &request(&["dev"], &[], false)).expect("a plan");
    assert_eq!(names(&plan), ["ui#dev", "web#dev"]);
    assert!(
        plan.tasks
            .iter()
            .all(|task| task.kind == TaskKind::LongRunning)
    );
    assert_eq!(waits_for(&plan, "web#dev"), Vec::<String>::new());
}

#[test]
fn reports_tasks_that_wait_for_each_other() {
    let workspace = workspace(&[
        ("a", &["build"], &["b"]),
        ("b", &["build"], &["c"]),
        ("c", &["build"], &["b"]),
    ]);
    let error = plan(&workspace, &request(&["build"], &[], false)).expect_err("a circle");
    assert!(
        error.to_string().ends_with("b#build → c#build → b#build"),
        "{error}"
    );
}

#[test]
fn ignores_a_circle_where_one_package_has_the_script() {
    let workspace = workspace(&[
        ("a", &["build"], &["b"]),
        ("b", &[], &["a"]),
        ("c", &["build"], &["a"]),
    ]);
    assert_eq!(run(&workspace, &["build"], &[]), ["a#build", "c#build"]);
}

#[test]
fn selects_packages_by_name_folder_and_relation() {
    let workspace = diamond();
    let selected = |filters: &[&str]| {
        let plan = plan(&workspace, &request(&["build"], filters, true)).expect("a plan");
        plan.tasks
            .into_iter()
            .map(|task| task.id.package)
            .collect::<Vec<_>>()
    };
    assert_eq!(selected(&["left"]), ["left"]);
    assert_eq!(selected(&["l*", "docs"]), ["docs", "left"]);
    assert_eq!(selected(&["./packages/d*"]), ["docs"]);
    assert_eq!(selected(&["left..."]), ["core", "left"]);
    assert_eq!(selected(&["...left"]), ["left", "web"]);
    assert_eq!(selected(&["{./packages/left}..."]), ["core", "left"]);
    assert_eq!(selected(&["!docs", "!web"]), ["core", "left", "right"]);
    assert_eq!(selected(&["web...", "!right"]), ["core", "left", "web"]);
}

#[test]
fn still_runs_dependencies_that_were_not_selected() {
    assert_eq!(
        run(&diamond(), &["build"], &["left", "!core"]),
        ["core#build", "left#build"]
    );
}

#[test]
fn reports_an_unknown_task_with_the_closest_name() {
    let error = plan(&diamond(), &request(&["buildd"], &[], false)).expect_err("unknown");
    assert_eq!(error.to_string(), "no package has a script named buildd");
    assert_eq!(error.hint(), "Did you mean build?");
}

#[test]
fn points_to_a_root_script_when_only_the_root_has_it() {
    let error = plan(&diamond(), &request(&["lint"], &[], false)).expect_err("unknown");
    assert_eq!(error.hint(), "Did you mean //#lint?");
}

#[test]
fn reports_a_package_without_the_named_task() {
    let error = plan(&diamond(), &request(&["docs#test"], &[], false)).expect_err("unknown");
    assert_eq!(error.to_string(), "docs has no script named test");
}

#[test]
fn reports_an_unknown_package_with_the_closest_name() {
    for (tasks, filters) in [
        (&["wbe#build"][..], &[][..]),
        (&["build"][..], &["wbe"][..]),
    ] {
        let error = plan(&diamond(), &request(tasks, filters, false)).expect_err("unknown");
        assert!(matches!(error, Error::UnknownPackage { name, .. } if name == "wbe"));
    }
}

#[test]
fn reports_filters_that_are_not_valid() {
    for filter in [
        "",
        "!",
        "...",
        "{./apps/*",
        "[]",
        "[main...]",
        "...[ main]",
        "./apps/[a",
    ] {
        let error = plan(&diamond(), &request(&["build"], &[filter], false)).expect_err(filter);
        assert!(matches!(error, Error::InvalidFilter { .. }), "{filter}");
    }
}

#[test]
fn warns_about_a_pattern_that_matches_nothing() {
    let plan = plan(&diamond(), &request(&["build"], &["x-*"], false)).expect("a plan");
    assert_eq!(
        plan.warnings,
        [Warning::UnmatchedFilter {
            filter: "x-*".to_owned()
        }]
    );
    assert!(plan.tasks.is_empty());
}

#[test]
fn runs_a_task_named_twice_once_and_without_a_warning() {
    let workspace = diamond();
    for tasks in [&["build", "build"][..], &["web#build", "build"][..]] {
        let plan = plan(&workspace, &request(tasks, &[], false)).expect("a plan");
        assert_eq!(plan.tasks.len(), 5);
        assert_eq!(plan.warnings, []);
    }
}

#[test]
fn reports_names_that_are_not_tasks() {
    for task in ["", "#build", "web#"] {
        let error = plan(&diamond(), &request(&[task], &[], false)).expect_err(task);
        assert!(matches!(error, Error::InvalidTask { .. }), "{task}");
    }
    for task in ["", "#build", "web#", "build"] {
        let error = axle_task_graph::why(&diamond(), &Config::default(), task, &Changed::default())
            .expect_err(task);
        assert!(matches!(error, Error::InvalidTask { .. }), "{task}");
    }
}

#[test]
fn waits_once_for_a_task_named_twice() {
    let files = [
        (
            "axle.toml",
            "[tasks.test]\ndependsOn = [\"build\", \"core#build\", \"^test\", \"^test\"]\n",
        ),
        (
            "packages/web/axle.toml",
            "[tasks.dev]\nwith = [\"docs#dev\", \"docs#dev\"]\n",
        ),
    ];
    let plan =
        configured(&diamond(), &files, &request(&["test"], &[], false)).expect("the plan is made");
    assert_eq!(waits_for(&plan, "core#test"), ["core#build"]);
    assert_eq!(
        waits_for(&plan, "web#test"),
        ["core#build", "core#test", "web#build"]
    );
    let plan = configured(&diamond(), &files, &request(&["dev"], &["web"], false))
        .expect("the plan is made");
    assert_eq!(find(&plan, "web#dev").with, [0]);
}

fn files(paths: &[&str]) -> Vec<RelativePath> {
    paths
        .iter()
        .map(|path| RelativePath::new(Path::new(path)))
        .collect()
}

fn changed(paths: &[&str]) -> Changed {
    Changed {
        files: files(paths),
        ..Changed::default()
    }
}

fn affected_names(workspace: &Workspace, changed: &Changed) -> Vec<String> {
    affected(workspace, changed, None)
        .iter()
        .zip(&workspace.packages)
        .filter(|(reason, _)| reason.is_some())
        .map(|(_, package)| package.name.clone())
        .collect()
}

#[test]
fn finds_the_changed_packages_and_their_dependents() {
    let workspace = diamond();
    let reasons = affected(&workspace, &changed(&["packages/left/src/index.ts"]), None);
    assert_eq!(
        reasons,
        [
            None,
            Some(Reason::Changed(files(&["packages/left/src/index.ts"]))),
            None,
            Some(Reason::Dependent { through: 1 }),
            None,
        ]
    );
}

#[test]
fn gives_a_file_to_the_deepest_package() {
    let mut workspace = workspace(&[("outer", &[], &[]), ("inner", &[], &[])]);
    workspace.packages[1].path = RelativePath::new(Path::new("packages/outer/inner"));
    assert_eq!(
        affected_names(&workspace, &changed(&["packages/outer/inner/a.ts"])),
        ["inner"]
    );
    assert_eq!(
        affected_names(&workspace, &changed(&["packages/outer/innerness.ts"])),
        ["outer"]
    );
}

#[test]
fn affects_everything_for_a_file_outside_every_package() {
    let workspace = diamond();
    let reasons = affected(
        &workspace,
        &changed(&["tsconfig.json", "packages/core/a.ts"]),
        None,
    );
    assert_eq!(
        reasons[0],
        Some(Reason::Changed(files(&["packages/core/a.ts"])))
    );
    assert_eq!(
        reasons[4],
        Some(Reason::Everything(files(&["tsconfig.json"])))
    );
    let deleted = affected(&workspace, &changed(&["packages/gone/index.ts"]), None);
    assert!(deleted.iter().all(Option::is_some));
}

#[test]
fn gives_every_file_to_a_package_at_the_root() {
    let mut workspace = workspace(&[("app", &["build"], &[])]);
    workspace.packages[0].path = RelativePath::new(Path::new(""));
    assert_eq!(
        affected_names(&workspace, &changed(&["src/main.ts", "README.md"])),
        ["app"]
    );
}

#[test]
fn affects_the_packages_a_lockfile_change_reaches() {
    let workspace = diamond();
    let lockfile = Changed {
        lockfile: vec![2],
        ..Changed::default()
    };
    let reasons = affected(&workspace, &lockfile, None);
    assert_eq!(reasons[2], Some(Reason::Lockfile));
    assert_eq!(reasons[3], Some(Reason::Dependent { through: 2 }));
    assert_eq!(affected_names(&workspace, &lockfile), ["right", "web"]);
    let everything = Changed {
        everything: true,
        ..Changed::default()
    };
    assert_eq!(
        affected(&workspace, &everything, None)[1],
        Some(Reason::Everything(Vec::new()))
    );
}

#[test]
fn affects_nothing_when_nothing_changed() {
    assert_eq!(
        affected_names(&diamond(), &Changed::default()),
        Vec::<String>::new()
    );
}

#[test]
fn runs_only_in_affected_packages() {
    let workspace = diamond();
    let reasons = affected(
        &workspace,
        &changed(&["packages/right/a.ts", "packages/docs/b.md"]),
        None,
    );
    let request = Request {
        affected: Some(reasons.iter().map(Option::is_some).collect()),
        ..request(&["build"], &[], false)
    };
    assert_eq!(
        names(&plan(&workspace, &request).expect("a plan")),
        [
            "core#build",
            "docs#build",
            "left#build",
            "right#build",
            "web#build"
        ]
    );
    let only = Request {
        only: true,
        ..request.clone()
    };
    assert_eq!(
        names(&plan(&workspace, &only).expect("a plan")),
        ["docs#build", "right#build", "web#build"]
    );
    let filtered = Request {
        filters: vec!["./packages/w*".to_owned()],
        ..request
    };
    assert_eq!(
        names(&plan(&workspace, &filtered).expect("a plan")),
        ["core#build", "left#build", "right#build", "web#build"]
    );
}

#[test]
fn reads_git_ranges_in_filters() {
    let filters: Vec<String> = [
        "[main]",
        "...[main]",
        "./apps/*[v1...v2]",
        "!web[main]",
        "core",
    ]
    .iter()
    .map(|&filter| filter.to_owned())
    .collect();
    let main = Range {
        base: "main".to_owned(),
        head: None,
    };
    let between = Range {
        base: "v1".to_owned(),
        head: Some("v2".to_owned()),
    };
    assert_eq!(
        ranges(&filters).expect("the filters are valid"),
        [main, between]
    );
}

#[test]
fn selects_packages_changed_in_a_git_range() {
    let workspace = diamond();
    let main = Range {
        base: "main".to_owned(),
        head: None,
    };
    let changed = HashMap::from([(main, vec![false, true, false, false, false])]);
    let select = |filter: &str| {
        let request = Request {
            changed: changed.clone(),
            ..request(&["build"], &[filter], true)
        };
        names(&plan(&workspace, &request).expect("a plan"))
    };
    assert_eq!(select("[main]"), ["left#build"]);
    assert_eq!(select("...[main]"), ["left#build", "web#build"]);
    assert_eq!(select("[main]..."), ["core#build", "left#build"]);
    assert_eq!(select("./packages/l*[main]"), ["left#build"]);
    assert_eq!(select("./packages/r*[main]"), Vec::<String>::new());
    assert_eq!(select("{left}[main]"), ["left#build"]);
    assert_eq!(
        select("!...[main]"),
        ["core#build", "docs#build", "right#build"]
    );
}

#[test]
fn stays_quiet_when_no_package_is_affected() {
    let request = Request {
        affected: Some(vec![false; 5]),
        ..request(&["build"], &[], false)
    };
    let plan = plan(&diamond(), &request).expect("a plan");
    assert_eq!(names(&plan), Vec::<String>::new());
    assert_eq!(plan.warnings, []);
}

fn find<'a>(plan: &'a Plan, name: &str) -> &'a axle_task_graph::Task {
    plan.tasks
        .iter()
        .find(|task| task.id.to_string() == name)
        .expect("the task is planned")
}

#[test]
fn waits_for_what_depends_on_lists() {
    let files = [
        (
            "axle.toml",
            "[tasks.test]\ndependsOn = [\"build\", \"^test\"]\n",
        ),
        (
            "packages/web/axle.toml",
            "[tasks.build]\ndependsOn = [\"docs#build\"]\n",
        ),
    ];
    let plan = configured(&diamond(), &files, &request(&["test"], &["web"], false))
        .expect("the plan is made");
    assert_eq!(waits_for(&plan, "web#test"), ["core#test", "web#build"]);
    assert_eq!(waits_for(&plan, "web#build"), ["docs#build"]);
    assert_eq!(waits_for(&plan, "core#test"), ["core#build"]);
    assert!(!names(&plan).contains(&"left#build".to_owned()));
}

#[test]
fn orders_tasks_named_together_by_depends_on() {
    let files = [("axle.toml", "[tasks.test]\ndependsOn = [\"build\"]\n")];
    let plan = configured(
        &diamond(),
        &files,
        &request(&["test", "build"], &["core"], true),
    )
    .expect("the plan is made");
    assert_eq!(names(&plan), ["core#build", "core#test"]);
    assert_eq!(waits_for(&plan, "core#test"), ["core#build"]);
}

#[test]
fn accepts_a_declared_task_that_no_package_has_a_script_for() {
    let files = [(
        "axle.toml",
        "[tasks.topo]\ndependsOn = [\"^topo\"]\n\n[tasks.build]\ndependsOn = [\"^topo\"]\n",
    )];
    let plan = configured(&diamond(), &files, &request(&["build"], &["web"], false))
        .expect("the plan is made");
    assert_eq!(names(&plan), ["web#build"]);
    assert_eq!(waits_for(&plan, "web#build"), Vec::<String>::new());
}

#[test]
fn names_where_an_unknown_dependency_was_written() {
    let files = [("axle.toml", "[tasks.build]\ndependsOn = [\"^biuld\"]\n")];
    let error = configured(&diamond(), &files, &request(&["build"], &[], false))
        .expect_err("biuld is no task");
    assert_eq!(
        error.to_string(),
        "dependsOn of core#build at axle.toml:2 names ^biuld, which isn't a task in this repository"
    );
    assert_eq!(error.hint(), "Did you mean build?");
    let files = [("axle.toml", "[tasks.dev]\nwith = [\"nobody#dev\"]\n")];
    let error = configured(&diamond(), &files, &request(&["dev"], &[], false))
        .expect_err("nobody is no package");
    assert!(
        error
            .to_string()
            .starts_with("with of web#dev at axle.toml:2"),
        "{error}"
    );
}

#[test]
fn makes_tasks_persistent_by_setting_or_by_name() {
    let files = [
        (
            "axle.toml",
            "[tasks.test]\npersistent = true\nready = { log = \"watching\" }\n",
        ),
        (
            "packages/docs/axle.toml",
            "[tasks.dev]\npersistent = false\n",
        ),
    ];
    let plan = configured(&diamond(), &files, &request(&["dev", "test"], &[], false))
        .expect("the plan is made");
    assert_eq!(find(&plan, "web#dev").kind, TaskKind::LongRunning);
    assert_eq!(find(&plan, "docs#dev").kind, TaskKind::Script);
    assert_eq!(find(&plan, "core#test").kind, TaskKind::LongRunning);
    assert_eq!(waits_for(&plan, "web#test"), Vec::<String>::new());
}

#[test]
fn refuses_to_wait_for_a_persistent_task_without_a_ready_check() {
    let waiting = [("axle.toml", "[tasks.test]\ndependsOn = [\"docs#dev\"]\n")];
    let error = configured(&diamond(), &waiting, &request(&["test"], &["core"], false))
        .expect_err("docs#dev never ends");
    assert_eq!(
        error.to_string(),
        "core#test waits for docs#dev, which runs until stopped and has no ready check, so it would wait forever"
    );
    let ready = [
        waiting[0],
        (
            "packages/docs/axle.toml",
            "[tasks.dev]\nready = { port = 4321 }\n",
        ),
    ];
    let plan = configured(&diamond(), &ready, &request(&["test"], &["core"], false))
        .expect("docs#dev says when it is ready");
    assert_eq!(waits_for(&plan, "core#test"), ["docs#dev"]);
}

#[test]
fn starts_tasks_alongside_a_persistent_task() {
    let files = [(
        "packages/web/axle.toml",
        "[tasks.dev]\nwith = [\"docs#dev\"]\n",
    )];
    let plan = configured(&diamond(), &files, &request(&["dev"], &["web"], false))
        .expect("the plan is made");
    assert_eq!(names(&plan), ["docs#dev", "web#dev"]);
    let web = find(&plan, "web#dev");
    assert_eq!(web.with, [0]);
    assert_eq!(web.waits_for, Vec::<usize>::new());
    assert!(!find(&plan, "docs#dev").requested);
}

#[test]
fn chooses_the_variant_of_each_task_that_has_it() {
    let files = [(
        "packages/web/axle.toml",
        "[tasks.build.variants.dev]\narguments = [\"--dev\"]\n\n[tasks.build.variants.prod]\narguments = [\"--prod\"]\n",
    )];
    let mut chosen = request(&["build"], &["web..."], false);
    chosen.variant = Some("dev".to_owned());
    let plan = configured(&diamond(), &files, &chosen).expect("the plan is made");
    let web = find(&plan, "web#build");
    assert_eq!(web.variant.as_deref(), Some("dev"));
    assert_eq!(web.config.arguments(), ["--dev"]);
    assert_eq!(find(&plan, "core#build").variant, None);
    chosen.variant = Some("staging".to_owned());
    let error = configured(&diamond(), &files, &chosen).expect_err("no task has staging");
    assert_eq!(
        error.to_string(),
        "no selected task has a variant named staging; the variants are dev, prod"
    );
    assert_eq!(
        error.hint(),
        "Choose one of these, or add the variant under [tasks.<name>.variants] in axle.toml."
    );
}

#[test]
fn execs_a_command_in_the_chosen_packages_through_those_left_out() {
    let workspace = diamond();
    let command = ["tsc".to_owned(), "--noEmit".to_owned()];
    let plan = axle_task_graph::exec(
        &workspace,
        &Config::default(),
        &request(&[], &["!left", "!right"], false),
        &command,
    )
    .expect("the plan is made");
    assert_eq!(names(&plan), ["core#exec", "docs#exec", "web#exec"]);
    assert_eq!(waits_for(&plan, "web#exec"), ["core#exec"]);
    let web = &plan.tasks[2];
    assert_eq!(web.folder.as_str(), "packages/web");
    assert!(!web.config.cache());
    assert_eq!(
        web.config
            .command
            .as_ref()
            .map(|found| found.value.as_str()),
        Some("tsc")
    );
    assert_eq!(web.config.arguments(), ["--noEmit"]);
}
