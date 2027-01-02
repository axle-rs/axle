use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use axle_hash::{
    Change, Context, Difference, Extra, Footprint, Hash, Inputs, Lockfile, Runtime, differences,
    files, footprint_key, footprinted, inputs, node_version, produced,
};
use axle_paths::RelativePath;
use axle_repository::{Kind, Package, PackageKind, PackageManager, Workspace};
use axle_task_graph::{Request, plan};
use axle_test_utils::{TempDir, commit, git, git_repo, repo, write};

const NONE: [String; 0] = [];

const FILES: [(&str, &str); 10] = [
    ("package.json", r#"{ "name": "root" }"#),
    ("tsconfig.json", "{}"),
    (".gitignore", "dist/\n.env.local\n"),
    ("packages/core/package.json", r#"{ "name": "core" }"#),
    ("packages/core/src/a.ts", "export const a = 1"),
    ("packages/ui/package.json", r#"{ "name": "ui" }"#),
    ("packages/ui/src/b.ts", "export const b = 2"),
    ("packages/web/package.json", r#"{ "name": "web" }"#),
    ("packages/web/src/c.ts", "export const c = 3"),
    ("packages/other/x.ts", "export const x = 4"),
];

fn workspace(root: &Path, resolved: &[&str]) -> Workspace {
    let package = |name: &str, scripts: &[&str], dependencies: &[&str]| Package {
        name: name.to_owned(),
        path: RelativePath::new(&Path::new("packages").join(name)),
        kind: PackageKind::Package,
        scripts: scripts.iter().map(|&script| script.to_owned()).collect(),
        dependencies: dependencies.iter().map(|&name| name.to_owned()).collect(),
        tags: Vec::new(),
        ranges: Vec::new(),
        resolved: if name == "core" {
            resolved.iter().map(|&entry| entry.to_owned()).collect()
        } else {
            Vec::new()
        },
        plugin: None,
    };
    Workspace {
        root: root.to_path_buf(),
        kind: Kind::Monorepo,
        root_scripts: vec!["lint".to_owned()],
        root_ranges: Vec::new(),
        package_manager: PackageManager::Pnpm,
        packages: vec![
            package("core", &["build"], &[]),
            package("ui", &["test"], &["core"]),
            package("web", &["build", "dev"], &["ui"]),
            package("other", &["build"], &[]),
        ],
        plugin_lockfiles: Vec::new(),
        patterns: Vec::new(),
        warnings: Vec::new(),
    }
}

struct Setup<'a> {
    tasks: &'a [&'a str],
    lockfile: Option<Lockfile<'a>>,
    runtime: Runtime,
    arguments: Vec<String>,
    env: BTreeMap<String, String>,
    commands: BTreeMap<String, String>,
    variant: Option<&'a str>,
    resolved: &'a [&'a str],
    footprints: Option<&'a BTreeMap<String, Footprint>>,
}

impl Default for Setup<'_> {
    fn default() -> Self {
        Self {
            tasks: &["build"],
            lockfile: None,
            runtime: Runtime::new("pnpm", None),
            arguments: Vec::new(),
            env: BTreeMap::new(),
            commands: BTreeMap::new(),
            variant: None,
            resolved: &[],
            footprints: None,
        }
    }
}

fn computed(root: &Path, setup: &Setup<'_>) -> HashMap<String, Option<Inputs>> {
    let workspace = workspace(root, setup.resolved);
    let request = Request {
        tasks: setup.tasks.iter().map(|&task| task.to_owned()).collect(),
        variant: setup.variant.map(str::to_owned),
        ..Request::default()
    };
    let folders: Vec<&str> = workspace
        .packages
        .iter()
        .map(|package| package.path.as_str())
        .collect();
    let settings = axle_config::read_root(root).expect("the root settings are read");
    let config =
        axle_config::read_projects(root, settings, &folders).expect("the settings are read");
    let plan = plan(&workspace, &config, &request).expect("the plan is made");
    let files = files(root).expect("the files are hashed");
    let context = Context {
        workspace: &workspace,
        files: &files,
        lockfile: setup.lockfile,
        runtime: &setup.runtime,
        arguments: &setup.arguments,
        footprints: setup.footprints,
    };
    let extras = vec![
        Extra {
            env: setup.env.clone(),
            files: vec!["packages/web/.env.local".to_owned()],
            commands: setup.commands.clone(),
        };
        plan.tasks.len()
    ];
    let found = inputs(&context, &plan, &extras).expect("the inputs are found");
    plan.tasks
        .iter()
        .map(|task| task.id.to_string())
        .zip(found)
        .collect()
}

fn hashes(root: &Path, setup: &Setup<'_>) -> BTreeMap<String, Hash> {
    computed(root, setup)
        .into_iter()
        .filter_map(|(task, inputs)| inputs.map(|inputs| (task, inputs.hash())))
        .collect()
}

fn hashes_now(root: &Path) -> BTreeMap<String, Hash> {
    hashes(root, &Setup::default())
}

fn changed(before: &BTreeMap<String, Hash>, after: &BTreeMap<String, Hash>) -> Vec<String> {
    before
        .iter()
        .filter(|(task, hash)| after.get(*task) != Some(*hash))
        .map(|(task, _)| task.clone())
        .collect()
}

fn after_writing(dir: &TempDir, files: &[(&str, &str)]) -> Vec<String> {
    let before = hashes_now(dir.path());
    write(dir.path(), files);
    changed(&before, &hashes_now(dir.path()))
}

#[test]
fn gives_the_same_hashes_when_nothing_changes() {
    let dir = git_repo(&FILES);
    let before = hashes_now(dir.path());
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        ["core#build", "other#build", "web#build"]
    );
    assert_eq!(before, hashes_now(dir.path()));
}

#[test]
fn misses_a_task_whose_own_file_changed() {
    let dir = git_repo(&FILES);
    assert_eq!(
        after_writing(&dir, &[("packages/web/src/c.ts", "changed")]),
        ["web#build"]
    );
}

#[test]
fn misses_the_tasks_that_wait_for_a_changed_task() {
    let dir = git_repo(&FILES);
    assert_eq!(
        after_writing(&dir, &[("packages/core/src/a.ts", "changed")]),
        ["core#build", "web#build"]
    );
}

#[test]
fn misses_a_task_whose_transit_package_changed() {
    let dir = git_repo(&FILES);
    assert_eq!(
        after_writing(&dir, &[("packages/ui/src/b.ts", "changed")]),
        ["web#build"]
    );
}

#[test]
fn counts_every_dependency_when_a_task_waits_for_a_task_no_package_has() {
    let mut files = FILES.to_vec();
    files.push((
        "axle.toml",
        "[tasks.topo]\n\n[tasks.build]\ndependsOn = [\"^topo\"]\n",
    ));
    let dir = git_repo(&files);
    assert_eq!(
        after_writing(&dir, &[("packages/core/src/a.ts", "changed")]),
        ["core#build", "web#build"]
    );
}

#[test]
fn misses_a_task_when_a_file_is_added_or_removed() {
    let dir = git_repo(&FILES);
    assert_eq!(
        after_writing(&dir, &[("packages/other/new.ts", "new")]),
        ["other#build"]
    );
    let before = hashes_now(dir.path());
    fs::remove_file(dir.path().join("packages/other/x.ts")).expect("the file is removed");
    assert_eq!(changed(&before, &hashes_now(dir.path())), ["other#build"]);
}

#[test]
fn misses_every_task_when_a_file_outside_the_packages_changed() {
    let dir = git_repo(&FILES);
    assert_eq!(
        after_writing(&dir, &[("tsconfig.json", r#"{ "strict": true }"#)]),
        ["core#build", "other#build", "web#build"]
    );
}

#[test]
fn ignores_files_git_ignores_unless_they_are_named() {
    let dir = git_repo(&FILES);
    assert_eq!(
        after_writing(&dir, &[("packages/web/dist/out.js", "built")]),
        NONE
    );
    assert_eq!(
        after_writing(&dir, &[("packages/web/.env.local", "API=1")]),
        ["core#build", "other#build", "web#build"]
    );
}

#[test]
fn keeps_the_hash_when_a_change_is_committed() {
    let dir = git_repo(&FILES);
    write(dir.path(), &[("packages/web/src/c.ts", "changed")]);
    let before = hashes_now(dir.path());
    commit(dir.path(), "changed");
    assert_eq!(before, hashes_now(dir.path()));
}

#[test]
fn keeps_the_hash_when_a_change_with_windows_line_endings_is_committed() {
    let dir = git_repo(&FILES);
    let _ = git(dir.path(), &["config", "core.autocrlf", "true"]);
    write(
        dir.path(),
        &[("packages/web/src/c.ts", "export const c = 4\r\n")],
    );
    let before = hashes_now(dir.path());
    let _ = git(dir.path(), &["-c", "core.autocrlf=true", "add", "--all"]);
    let _ = git(dir.path(), &["commit", "--quiet", "-m", "changed"]);
    assert_eq!(before, hashes_now(dir.path()));
}

#[test]
fn gives_a_changed_file_without_filters_the_id_of_its_bytes() {
    let dir = git_repo(&FILES);
    write(
        dir.path(),
        &[
            ("packages/core/src/a.ts", "changed"),
            ("new file.ts", "new"),
        ],
    );
    let found = files(dir.path()).expect("the files are hashed");
    for path in ["packages/core/src/a.ts", "new file.ts"] {
        let (_, id) = found
            .entries()
            .iter()
            .find(|(found, _)| found.as_str() == path)
            .expect("the file is listed");
        let raw = git(dir.path(), &["hash-object", "--no-filters", path]);
        assert_eq!(id.as_str(), raw.trim(), "{path}");
    }
}

#[test]
fn misses_when_only_the_executable_bit_changes() {
    let dir = git_repo(&FILES);
    let file = "packages/other/x.ts";
    let executable = |on: bool| {
        let _ = git(
            dir.path(),
            &[
                "update-index",
                if on { "--chmod=+x" } else { "--chmod=-x" },
                file,
            ],
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if on { 0o755 } else { 0o644 };
            fs::set_permissions(dir.path().join(file), fs::Permissions::from_mode(mode))
                .expect("the mode is set");
        }
        hashes_now(dir.path())
    };
    let before = hashes_now(dir.path());
    assert_eq!(changed(&before, &executable(true)), ["other#build"]);
    let found = files(dir.path()).expect("the files are hashed");
    assert!(
        found
            .entries()
            .iter()
            .any(|(path, id)| path.as_str() == file && id.as_str().ends_with("+x"))
    );
    assert_eq!(before, executable(false));
}

#[test]
fn gives_the_same_file_ids_without_git() {
    let tracked = git_repo(&FILES);
    let plain = repo(&FILES);
    let ids = |root: &Path| {
        files(root)
            .expect("the files are hashed")
            .entries()
            .to_vec()
    };
    assert_eq!(ids(tracked.path()), ids(plain.path()));
    let blob = git(tracked.path(), &["hash-object", "packages/core/src/a.ts"]);
    let found = ids(plain.path());
    let (_, id) = found
        .iter()
        .find(|(path, _)| path.as_str() == "packages/core/src/a.ts")
        .expect("the file is listed");
    assert_eq!(id.as_str(), blob.trim());
}

fn uses(sets: &[&[&str]]) -> Vec<BTreeSet<String>> {
    sets.iter()
        .map(|set| set.iter().map(|&item| item.to_owned()).collect())
        .collect()
}

#[test]
fn follows_the_versions_each_package_uses_instead_of_the_lockfile() {
    let dir = git_repo(&FILES);
    write(dir.path(), &[("pnpm-lock.yaml", "one")]);
    let before = uses(&[&[], &["a@1.0.0"], &[], &["b@1.0.0"], &[]]);
    let after = uses(&[&[], &["a@1.0.1"], &[], &["b@1.0.0"], &[]]);
    let with = |uses: &[BTreeSet<String>], dir: &TempDir| {
        hashes(
            dir.path(),
            &Setup {
                lockfile: Some(Lockfile {
                    file: "pnpm-lock.yaml",
                    uses: Some(uses),
                }),
                ..Setup::default()
            },
        )
    };
    let first = with(&before, &dir);
    write(dir.path(), &[("pnpm-lock.yaml", "two")]);
    assert_eq!(changed(&first, &with(&before, &dir)), NONE);
    assert_eq!(
        changed(&first, &with(&after, &dir)),
        ["core#build", "web#build"]
    );
    let root = uses(&[&["c@1.0.0"], &["a@1.0.0"], &[], &["b@1.0.0"], &[]]);
    assert_eq!(changed(&first, &with(&root, &dir)).len(), 3);
}

#[test]
fn follows_the_versions_a_plugin_project_resolves() {
    let dir = git_repo(&FILES);
    let with = |resolved: &[&str]| {
        hashes(
            dir.path(),
            &Setup {
                resolved,
                ..Setup::default()
            },
        )
    };
    let first = with(&["python:fastapi@0.135.1"]);
    assert_eq!(changed(&first, &with(&["python:fastapi@0.135.1"])), NONE);
    assert_eq!(
        changed(&first, &with(&["python:fastapi@0.136.0"])),
        ["core#build", "web#build"]
    );
}

#[test]
fn hashes_an_unreadable_lockfile_as_a_whole() {
    let dir = git_repo(&FILES);
    let setup = Setup {
        lockfile: Some(Lockfile {
            file: "pnpm-lock.yaml",
            uses: None,
        }),
        ..Setup::default()
    };
    write(dir.path(), &[("pnpm-lock.yaml", "one")]);
    let before = hashes(dir.path(), &setup);
    write(dir.path(), &[("pnpm-lock.yaml", "two")]);
    assert_eq!(changed(&before, &hashes(dir.path(), &setup)).len(), 3);
}

#[test]
fn hashes_variables_without_keeping_their_values() {
    let dir = git_repo(&FILES);
    let setup = |value: &str| Setup {
        env: BTreeMap::from([("API_URL".to_owned(), value.to_owned())]),
        ..Setup::default()
    };
    let before = hashes(dir.path(), &setup("https://one.example"));
    assert_eq!(before, hashes(dir.path(), &setup("https://one.example")));
    let after = hashes(dir.path(), &setup("https://two.example"));
    assert_eq!(changed(&before, &after).len(), 3);
    let found = computed(dir.path(), &setup("https://one.example"));
    let inputs = found["core#build"].as_ref().expect("the task is hashed");
    assert!(!inputs.env["API_URL"].contains("example"));
}

#[test]
fn gives_arguments_only_to_the_tasks_that_were_named() {
    let dir = git_repo(&FILES);
    let setup = Setup {
        tasks: &["web#build"],
        arguments: vec!["--mode=test".to_owned()],
        ..Setup::default()
    };
    let found = computed(dir.path(), &setup);
    let arguments = |task: &str| found[task].as_ref().expect("hashed").arguments.clone();
    assert_eq!(arguments("web#build"), ["--mode=test"]);
    assert_eq!(arguments("core#build"), NONE);
}

#[test]
fn misses_when_the_package_manager_changes() {
    let dir = git_repo(&FILES);
    let before = hashes_now(dir.path());
    let after = hashes(
        dir.path(),
        &Setup {
            runtime: Runtime::new("npm", None),
            ..Setup::default()
        },
    );
    assert_eq!(changed(&before, &after).len(), 3);
}

#[test]
fn gives_a_root_task_every_file_and_skips_long_running_tasks() {
    let dir = git_repo(&FILES);
    let found = computed(
        dir.path(),
        &Setup {
            tasks: &["//#lint", "dev"],
            ..Setup::default()
        },
    );
    let lint = found["//#lint"].as_ref().expect("the root task is hashed");
    assert_eq!(lint.files.len(), FILES.len());
    assert!(found["web#dev"].is_none());
}

#[test]
fn explains_what_differs_between_two_runs() {
    let dir = git_repo(&FILES);
    let lockfile = |uses| Lockfile {
        file: "pnpm-lock.yaml",
        uses: Some(uses),
    };
    let old = uses(&[&[], &[], &[], &["is-odd@3.0.0"], &[]]);
    let new = uses(&[&[], &[], &[], &["is-odd@3.0.1"], &[]]);
    let before = computed(
        dir.path(),
        &Setup {
            lockfile: Some(lockfile(&old)),
            ..Setup::default()
        },
    );
    write(
        dir.path(),
        &[
            ("packages/core/src/a.ts", "changed"),
            ("packages/web/src/d.ts", "new"),
        ],
    );
    fs::remove_file(dir.path().join("packages/web/src/c.ts")).expect("the file is removed");
    let after = computed(
        dir.path(),
        &Setup {
            lockfile: Some(lockfile(&new)),
            env: BTreeMap::from([("API_URL".to_owned(), "x".to_owned())]),
            ..Setup::default()
        },
    );
    let web = |found: &HashMap<String, Option<Inputs>>| {
        found["web#build"].clone().expect("the task is hashed")
    };
    let file = |path: &str, change| Difference::File {
        path: path.to_owned(),
        change,
    };
    assert_eq!(
        differences(&web(&before), &web(&after)),
        [
            file("packages/web/src/c.ts", Change::Removed),
            file("packages/web/src/d.ts", Change::Added),
            Difference::Variable {
                name: "API_URL".to_owned(),
                change: Change::Added
            },
            Difference::Dependency {
                task: "core#build".to_owned(),
                change: Change::Changed
            },
            Difference::Version {
                name: "is-odd".to_owned(),
                before: vec!["3.0.0".to_owned()],
                after: vec!["3.0.1".to_owned()],
            },
        ]
    );
}

#[test]
fn misses_a_renamed_file_and_hits_again_once_it_is_back() {
    let dir = git_repo(&FILES);
    let before = hashes_now(dir.path());
    let old = dir.path().join("packages/other/x.ts");
    let new = dir.path().join("packages/other/y.ts");
    fs::rename(&old, &new).expect("the file is renamed");
    assert_eq!(changed(&before, &hashes_now(dir.path())), ["other#build"]);
    fs::rename(&new, &old).expect("the file is renamed back");
    assert_eq!(before, hashes_now(dir.path()));
}

#[test]
fn keeps_the_hash_when_only_a_file_time_changes() {
    let dir = git_repo(&FILES);
    let before = hashes_now(dir.path());
    let later = SystemTime::now() + Duration::from_hours(1);
    fs::File::options()
        .write(true)
        .open(dir.path().join("packages/core/src/a.ts"))
        .and_then(|file| file.set_modified(later))
        .expect("the file time changes");
    assert_eq!(before, hashes_now(dir.path()));
}

#[test]
fn misses_when_another_version_of_node_runs_the_tasks() {
    let dir = git_repo(&FILES);
    let with = |node: &str| {
        hashes(
            dir.path(),
            &Setup {
                runtime: Runtime::new("pnpm", Some(node.to_owned())),
                ..Setup::default()
            },
        )
    };
    let before = with("v22.0.0");
    assert_eq!(before, with("v22.0.0"));
    assert_eq!(changed(&before, &with("v24.0.0")).len(), 3);
}

#[test]
fn misses_when_the_output_of_a_command_input_changes() {
    let dir = git_repo(&FILES);
    let with = |output: Option<&str>| {
        computed(
            dir.path(),
            &Setup {
                tasks: &["other#build"],
                commands: output
                    .map(|output| ("node --version".to_owned(), output.to_owned()))
                    .into_iter()
                    .collect(),
                ..Setup::default()
            },
        )["other#build"]
            .clone()
            .expect("the task is hashed")
    };
    let without = with(None);
    let before = with(Some("v24.0.0\n"));
    assert_eq!(before.hash(), with(Some("v24.0.0\n")).hash());
    let command = |change| Difference::Command {
        command: "node --version".to_owned(),
        change,
    };
    assert_eq!(
        differences(&before, &with(Some("v26.0.0\n"))),
        [command(Change::Changed)]
    );
    assert_eq!(differences(&without, &before), [command(Change::Added)]);
    let stored = serde_json::to_value(&without).expect("the inputs are stored as JSON");
    assert!(stored.get("commands").is_none(), "{stored}");
}

#[test]
fn explains_changed_arguments_variables_and_runtime() {
    let dir = git_repo(&FILES);
    let run = |arguments: &[&str], env: &[(&str, &str)], manager: &str, node: Option<&str>| {
        let found = computed(
            dir.path(),
            &Setup {
                tasks: &["web#build"],
                arguments: arguments
                    .iter()
                    .map(|&argument| argument.to_owned())
                    .collect(),
                env: env
                    .iter()
                    .map(|&(name, value)| (name.to_owned(), value.to_owned()))
                    .collect(),
                runtime: Runtime::new(manager, node.map(ToOwned::to_owned)),
                ..Setup::default()
            },
        );
        found["web#build"].clone().expect("the task is hashed")
    };
    let before = run(&["--watch"], &[("A", "1"), ("B", "1")], "pnpm", None);
    write(dir.path(), &[("packages/web/src/c.ts", "changed")]);
    let after = run(
        &["--mode=test"],
        &[("A", "2"), ("C", "1")],
        "npm",
        Some("v24.0.0"),
    );
    let variable = |name: &str, change| Difference::Variable {
        name: name.to_owned(),
        change,
    };
    assert_eq!(
        differences(&before, &after),
        [
            Difference::File {
                path: "packages/web/src/c.ts".to_owned(),
                change: Change::Changed,
            },
            variable("A", Change::Changed),
            variable("B", Change::Removed),
            variable("C", Change::Added),
            Difference::Dependency {
                task: "core#build".to_owned(),
                change: Change::Changed,
            },
            Difference::Arguments {
                before: vec!["--watch".to_owned()],
                after: vec!["--mode=test".to_owned()],
            },
            Difference::Setting {
                what: "the package manager",
                before: "pnpm".to_owned(),
                after: "npm".to_owned(),
            },
            Difference::Setting {
                what: "the version of node",
                before: "none".to_owned(),
                after: "v24.0.0".to_owned(),
            },
        ]
    );
}

#[test]
fn hashes_the_configured_command_arguments_and_variant() {
    let dir = repo(&FILES);
    write(
        dir.path(),
        &[(
            "packages/web/axle.toml",
            "[tasks.build]\ncommand = \"vite build\"\narguments = [\"--minify\"]\n\n[tasks.build.variants.dev]\narguments = [\"--mode\", \"development\"]\n",
        )],
    );
    let task = |variant| {
        let setup = Setup {
            variant,
            ..Setup::default()
        };
        computed(dir.path(), &setup)
            .remove("web#build")
            .flatten()
            .expect("web#build is hashed")
    };
    let plain = task(None);
    assert_eq!(plain.command.as_deref(), Some("vite build"));
    assert_eq!(plain.arguments, ["--minify"]);
    let dev = task(Some("dev"));
    assert_eq!(
        differences(&plain, &dev),
        [
            Difference::Arguments {
                before: vec!["--minify".to_owned()],
                after: vec!["--mode".to_owned(), "development".to_owned()],
            },
            Difference::Setting {
                what: "the variant",
                before: "none".to_owned(),
                after: "dev".to_owned(),
            },
        ]
    );
    let mut script = plain.clone();
    script.command = None;
    assert_eq!(
        differences(&script, &plain),
        [Difference::Setting {
            what: "the command",
            before: "the package.json script".to_owned(),
            after: "vite build".to_owned(),
        }]
    );
}

#[test]
fn remembers_the_version_of_node_until_the_program_changes() {
    let Ok(program) = which::which("node") else {
        return;
    };
    let folder = repo(&[]);
    let remembered = folder.path().join("node.json");
    let version = node_version(&program, Some(&remembered)).expect("node prints its version");
    assert!(version.starts_with('v'), "{version}");
    let text = fs::read_to_string(&remembered).expect("the version is remembered");
    fs::write(&remembered, text.replace(&version, "v0.0.0")).expect("the file is written");
    assert_eq!(
        node_version(&program, Some(&remembered)).as_deref(),
        Some("v0.0.0")
    );
    let copy = folder
        .path()
        .join(program.file_name().expect("a file name"));
    fs::copy(&program, &copy).expect("node is copied");
    let runs = std::process::Command::new(&copy)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if !runs {
        return;
    }
    assert_eq!(node_version(&copy, Some(&remembered)), Some(version));
}

#[test]
fn hashes_without_an_entry_for_the_root_in_the_lockfile() {
    let dir = git_repo(&FILES);
    let setup = Setup {
        lockfile: Some(Lockfile {
            file: "pnpm-lock.yaml",
            uses: Some(&[]),
        }),
        ..Setup::default()
    };
    assert_eq!(hashes(dir.path(), &setup).len(), 3);
}

#[test]
fn tells_the_name_of_a_package_from_its_version() {
    let using = |uses: &[&str]| Inputs {
        task: "web#build".to_owned(),
        command: None,
        variant: None,
        arguments: Vec::new(),
        files: BTreeMap::new(),
        uses: uses.iter().map(|&item| item.to_owned()).collect(),
        env: BTreeMap::new(),
        commands: BTreeMap::new(),
        dependencies: BTreeMap::new(),
        runtime: Runtime::new("pnpm", None),
    };
    for (item, name, version) in [
        ("is-odd@3.0.1", "is-odd", "3.0.1"),
        ("@acme/ui@1.0.0", "@acme/ui", "1.0.0"),
        (
            "react-dom@19.0.0(react@19.0.0)",
            "react-dom",
            "19.0.0(react@19.0.0)",
        ),
        (
            "tool@git+ssh://git@github.com/acme/tool.git#1a2b3c",
            "tool",
            "git+ssh://git@github.com/acme/tool.git#1a2b3c",
        ),
        ("/@acme/ui@1.0.0", "/@acme/ui", "1.0.0"),
        ("python:fastapi@0.135.1", "python:fastapi", "0.135.1"),
        (
            "github.com/acme/tool/1a2b3c",
            "github.com/acme/tool/1a2b3c",
            "",
        ),
    ] {
        assert_eq!(
            differences(&using(&[]), &using(&[item])),
            [Difference::Version {
                name: name.to_owned(),
                before: Vec::new(),
                after: vec![version.to_owned()],
            }],
            "{item}"
        );
    }
}

#[test]
fn never_looks_for_outputs_outside_the_repository() {
    let dir = repo(&[("repo/dist/a.js", "a"), ("other/x.js", "x")]);
    let globs = [
        "../other/*".to_owned(),
        "other/*".to_owned(),
        "dist/*".to_owned(),
    ];
    assert_eq!(
        produced(&dir.path().join("repo"), &globs).expect("the outputs are found"),
        ["dist/a.js"]
    );
}

#[test]
fn counts_installed_folders_inside_an_output_folder() {
    let dir = repo(&[
        ("web/package.json", "{}"),
        ("web/.output/server/index.mjs", "server"),
        ("web/.output/server/node_modules/vue/index.mjs", "vue"),
        ("web/node_modules/vue/index.mjs", "installed"),
    ]);
    assert_eq!(
        produced(dir.path(), &["web/.output/**".to_owned()]).expect("the outputs are found"),
        [
            "web/.output/server/index.mjs",
            "web/.output/server/node_modules/vue/index.mjs"
        ]
    );
    assert_eq!(
        produced(dir.path(), &["web/**".to_owned()]).expect("the outputs are found"),
        ["web/.output/server/index.mjs", "web/package.json"]
    );
}

#[test]
fn counts_a_link_among_the_outputs() {
    let dir = repo(&[("dist/a.js", "a")]);
    let link = dir.path().join("dist").join("current.js");
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink("a.js", &link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file("a.js", &link);
    if made.is_err() {
        return;
    }
    assert_eq!(
        produced(dir.path(), &["dist/**".to_owned()]).expect("the outputs are found"),
        ["dist/a.js", "dist/current.js"]
    );
}

#[test]
fn reads_only_a_well_formed_hash() {
    let good = "0123456789abcdef".repeat(4);
    let read: Hash = serde_json::from_str(&format!("\"{good}\"")).expect("a hash");
    assert_eq!(read.as_str(), good);
    assert_eq!(
        serde_json::to_string(&read).expect("it serialises"),
        format!("\"{good}\"")
    );
    for bad in [
        String::new(),
        "abc".to_owned(),
        "../../../../etc/passwd".to_owned(),
        good.to_uppercase(),
        format!("{good}0"),
        format!("{}/", &good[1..]),
    ] {
        assert!(
            serde_json::from_str::<Hash>(&format!("\"{bad}\"")).is_err(),
            "{bad}"
        );
        assert_eq!(Hash::parse(&bad), None, "{bad}");
    }
}

fn web_footprint(root: &Path, read: &[&str]) -> BTreeMap<String, Footprint> {
    let declared = computed(root, &Setup::default())
        .remove("web#build")
        .flatten()
        .expect("web#build has inputs");
    BTreeMap::from([(
        "web#build".to_owned(),
        Footprint {
            key: footprint_key(&declared),
            read: read.iter().map(|file| (*file).to_owned()).collect(),
            known: declared.files.into_keys().collect(),
        },
    )])
}

fn after_writing_with(
    dir: &TempDir,
    footprints: &BTreeMap<String, Footprint>,
    files: &[(&str, &str)],
) -> Vec<String> {
    let setup = Setup {
        footprints: Some(footprints),
        ..Setup::default()
    };
    let before = hashes(dir.path(), &setup);
    write(dir.path(), files);
    changed(&before, &hashes(dir.path(), &setup))
}

#[test]
fn follows_the_files_a_task_read_instead_of_all_it_declares() {
    let dir = git_repo(&FILES);
    let footprints = web_footprint(
        dir.path(),
        &["packages/web/src/c.ts", "packages/other/x.ts"],
    );
    assert_eq!(
        after_writing_with(&dir, &footprints, &[("packages/ui/src/b.ts", "changed")]),
        NONE
    );
    assert_eq!(
        after_writing_with(&dir, &footprints, &[("packages/web/src/c.ts", "changed")]),
        ["web#build"]
    );
    assert_eq!(
        after_writing_with(&dir, &footprints, &[("packages/other/x.ts", "changed")]),
        ["other#build", "web#build"]
    );
    assert_eq!(
        after_writing_with(
            &dir,
            &footprints,
            &[(
                "packages/ui/package.json",
                r#"{ "name": "ui", "version": "2.0.0" }"#
            )]
        ),
        ["web#build"]
    );
}

#[test]
fn counts_a_file_added_after_a_footprint_was_recorded() {
    let dir = git_repo(&FILES);
    let footprints = web_footprint(dir.path(), &["packages/web/src/c.ts"]);
    assert_eq!(
        after_writing_with(&dir, &footprints, &[("packages/ui/src/new.ts", "new")]),
        ["web#build"]
    );
}

#[test]
fn leaves_a_footprint_recorded_for_another_command() {
    let dir = git_repo(&FILES);
    let mut footprints = web_footprint(dir.path(), &["packages/web/src/c.ts"]);
    if let Some(footprint) = footprints.get_mut("web#build") {
        footprint.key = "another".to_owned();
    }
    assert_eq!(
        after_writing_with(&dir, &footprints, &[("packages/ui/src/b.ts", "changed")]),
        ["web#build"]
    );
}

#[test]
fn says_what_a_task_declared_and_whether_its_footprint_was_used() {
    let dir = git_repo(&FILES);
    let footprints = web_footprint(dir.path(), &["packages/web/src/c.ts"]);
    let workspace = workspace(dir.path(), &[]);
    let request = Request {
        tasks: vec!["build".to_owned()],
        ..Request::default()
    };
    let folders: Vec<&str> = workspace
        .packages
        .iter()
        .map(|package| package.path.as_str())
        .collect();
    let settings = axle_config::read_root(dir.path()).expect("the root settings are read");
    let config =
        axle_config::read_projects(dir.path(), settings, &folders).expect("the settings are read");
    let plan = plan(&workspace, &config, &request).expect("the plan is made");
    let files = files(dir.path()).expect("the files are hashed");
    let runtime = Runtime::new("pnpm", None);
    let context = Context {
        workspace: &workspace,
        files: &files,
        lockfile: None,
        runtime: &runtime,
        arguments: &[],
        footprints: Some(&footprints),
    };
    let found = footprinted(&context, &plan, &[]).expect("the inputs are found");
    let place = plan
        .tasks
        .iter()
        .position(|task| task.id.to_string() == "web#build")
        .expect("web#build is planned");
    let declared = found.declared[place]
        .clone()
        .expect("web#build declares files");
    assert!(declared.narrowed);
    assert!(declared.files.contains("packages/ui/src/b.ts"));
    let kept = &found.inputs[place]
        .as_ref()
        .expect("web#build has inputs")
        .files;
    assert!(kept.contains_key("packages/web/src/c.ts"));
    assert!(!kept.contains_key("packages/ui/src/b.ts"));
}
