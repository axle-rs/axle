use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use axle_config::Continue;
use axle_paths::RelativePath;
use axle_repository::discover;
use axle_run::{Event, Launcher, Options, run};
use axle_scm::{Comparison, changes};
use axle_task_graph::{Changed, Plan, Request, Task, TaskId, TaskKind, affected, plan};
use axle_test_utils::{TempDir, borrowed, commit, fastest, git, git_repo, repo, write};

const PACKAGES: usize = 1000;
const RUNS: usize = 3;

fn monorepo() -> TempDir {
    let mut files = vec![
        (
            "package.json".to_owned(),
            r#"{ "workspaces": ["packages/*"] }"#.to_owned(),
        ),
        (
            "axle.toml".to_owned(),
            "[tasks.build]
outputs = [\"dist/**\"]
env = [\"API_URL\"]
"
            .to_owned(),
        ),
    ];
    for index in 0..PACKAGES {
        let dependency = if index > 0 {
            format!(r#""p{}": "workspace:*""#, index - 1)
        } else {
            String::new()
        };
        files.push((
            format!("packages/p{index}/package.json"),
            format!(r#"{{ "name": "p{index}", "scripts": {{ "build": "tsc" }}, "dependencies": {{ {dependency} }} }}"#),
        ));
        files.push((
            format!("packages/p{index}/axle.toml"),
            "[tasks.build]
outputs = [\"...\", \"types/**\"]
dependsOn = [\"^build\"]
setEnv = { MODE = \"production\" }
"
            .to_owned(),
        ));
    }
    repo(&borrowed(&files))
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing is only meaningful in a release build"
)]
fn discovers_a_thousand_packages_in_under_100_ms() {
    let dir = monorepo();
    let time = fastest(RUNS, || {
        let started = Instant::now();
        let workspace = discover(dir.path()).expect("the workspace is discovered");
        assert_eq!(workspace.packages.len(), PACKAGES);
        started.elapsed()
    });
    assert!(time < Duration::from_millis(100), "took {time:?}");
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing is only meaningful in a release build"
)]
fn plans_a_run_across_a_thousand_packages_in_under_150_ms() {
    let dir = monorepo();
    let request = Request {
        tasks: vec!["build".to_owned()],
        ..Request::default()
    };
    let time = fastest(RUNS, || {
        let started = Instant::now();
        let workspace = discover(dir.path()).expect("the workspace is discovered");
        let config = settings(&workspace);
        let plan = plan(&workspace, &config, &request).expect("the plan is made");
        assert_eq!(plan.tasks.len(), PACKAGES);
        started.elapsed()
    });
    assert!(time < Duration::from_millis(150), "took {time:?}");
}

#[test]
#[cfg_attr(
    any(debug_assertions, not(target_os = "linux")),
    ignore = "timing is only meaningful in a release build on Linux, where Git starts quickly"
)]
fn finds_what_a_thousand_changed_files_affect_in_under_150_ms() {
    let dir = monorepo();
    let _ = git(dir.path(), &["init", "--quiet"]);
    commit(dir.path(), "start");
    let changed: Vec<(String, String)> = (0..PACKAGES)
        .map(|index| (format!("packages/p{index}/index.ts"), String::new()))
        .collect();
    write(dir.path(), &borrowed(&changed));
    let comparison = Comparison::new(None, None, |_| None);
    let time = fastest(RUNS, || {
        let started = Instant::now();
        let workspace = discover(dir.path()).expect("the workspace is discovered");
        let found = changes(dir.path(), &comparison).expect("Git finds the changes");
        let reasons = affected(
            &workspace,
            &Changed {
                files: found.files,
                ..Changed::default()
            },
            None,
        );
        assert_eq!(reasons.iter().flatten().count(), PACKAGES);
        started.elapsed()
    });
    assert!(time < Duration::from_millis(150), "took {time:?}");
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing is only meaningful in a release build"
)]
fn adds_under_5_ms_to_each_task() {
    const TASKS: u32 = 20;
    let dir = repo(&[]);
    let (_stop, controls) = mpsc::channel();
    let program = env!("CARGO");
    let plan = Plan {
        tasks: (0..TASKS)
            .map(|index| Task {
                id: TaskId {
                    package: format!("p{index}"),
                    script: "build".to_owned(),
                },
                folder: RelativePath::new(Path::new("")),
                waits_for: Vec::new(),
                with: Vec::new(),
                kind: TaskKind::Script,
                requested: true,
                variant: None,
                inputs: None,
                selection: None,
                config: axle_config::Task::default(),
            })
            .collect(),
        global: None,
        warnings: Vec::new(),
    };
    let options = Options {
        root: dir.path().to_path_buf(),
        launcher: Launcher {
            program: program.into(),
            before_script: vec!["--version".to_owned()],
            separator: false,
        },
        concurrency: NonZeroUsize::MIN,
        continue_mode: Continue::Never,
        arguments: Vec::new(),
        environment: Vec::new(),
        strict_environment: None,
        cache: None,
        check_inputs: None,
        reads: None,
        terminal: None,
        inherited_tasks: Vec::new(),
        batchers: BTreeMap::new(),
    };
    let direct = fastest(RUNS, || {
        let started = Instant::now();
        for _ in 0..TASKS {
            let output = Command::new(program)
                .args(["--version", "build"])
                .current_dir(dir.path())
                .stdin(Stdio::null())
                .output()
                .expect("cargo runs");
            assert!(output.status.success());
        }
        started.elapsed()
    });
    let through_axle = fastest(RUNS, || {
        let started = Instant::now();
        let summary = run(&plan, &options, &controls, &mut |_: &Event| {});
        assert_eq!(summary.exit_code(), 0);
        started.elapsed()
    });
    let added = through_axle.saturating_sub(direct) / TASKS;
    assert!(added < Duration::from_millis(5), "added {added:?}");
}

#[test]
#[cfg_attr(
    any(debug_assertions, not(target_os = "linux")),
    ignore = "timing is only meaningful in a release build on Linux, where Git starts quickly"
)]
fn hashes_ten_thousand_unchanged_files_in_under_200_ms() {
    const FILES: usize = 10_000;
    let files: Vec<(String, String)> = (0..FILES)
        .map(|index| {
            (
                format!("packages/p{}/src/f{index}.ts", index % 100),
                format!("export const value = {index};\n"),
            )
        })
        .collect();
    let dir = git_repo(&borrowed(&files));
    let time = fastest(RUNS, || {
        let started = Instant::now();
        let found = axle_hash::files(dir.path()).expect("the files are hashed");
        assert_eq!(found.entries().len(), FILES);
        started.elapsed()
    });
    assert!(time < Duration::from_millis(200), "took {time:?}");
}

fn settings(workspace: &axle_repository::Workspace) -> axle_config::Config {
    let folders: Vec<&str> = workspace
        .packages
        .iter()
        .map(|package| package.path.as_str())
        .collect();
    let root = axle_config::read_root(&workspace.root).expect("the root settings are read");
    axle_config::read_projects(&workspace.root, root, &folders).expect("the settings are read")
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing is only meaningful in a release build"
)]
fn reads_and_merges_a_thousand_axle_toml_files_in_under_50_ms() {
    let dir = monorepo();
    let workspace = discover(dir.path()).expect("the workspace is discovered");
    let time = fastest(RUNS, || {
        let started = Instant::now();
        let config = settings(&workspace);
        for package in &workspace.packages {
            let task = config.task(package.path.as_str(), "build", None);
            assert_eq!(task.outputs().map(<[String]>::len), Some(2));
        }
        started.elapsed()
    });
    assert!(time < Duration::from_millis(50), "took {time:?}");
}
