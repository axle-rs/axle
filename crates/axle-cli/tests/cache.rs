use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use axle_test_utils::{TempDir, axle_command, events, git_repo, repo, stderr, stdout, write};
use serde_json::Value;

const BUILD: &str = r#"const fs = require("fs");
fs.mkdirSync("dist", { recursive: true });
fs.writeFileSync("dist/out.txt", require("./package.json").name + " " + (process.env.API_URL || "none"));
fs.writeFileSync("dist/run.txt", String(Math.random()));
console.log("built " + require("./package.json").name);
console.error("secret is " + (process.env.AXLE_TEST_SECRET || "hidden"));
"#;

struct Setup {
    dir: TempDir,
    cache: TempDir,
}

fn setup(toml: Option<&str>) -> Setup {
    let mut files = vec![
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "dist/\nnode_modules/\n.axle/\n"),
        (
            "packages/core/package.json",
            r#"{ "name": "core", "scripts": { "build": "node build.js", "dev": "node build.js" } }"#,
        ),
        ("packages/core/build.js", BUILD),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "node build.js" }, "dependencies": { "core": "*", "vite": "^7.0.0" } }"#,
        ),
        ("packages/web/build.js", BUILD),
        (
            "packages/docs/package.json",
            r#"{ "name": "docs", "scripts": { "build": "node build.js" } }"#,
        ),
        ("packages/docs/build.js", BUILD),
    ];
    if let Some(toml) = toml {
        files.push(("axle.toml", toml));
    }
    Setup {
        dir: git_repo(&files),
        cache: repo(&[]),
    }
}

impl Setup {
    fn command(&self, args: &[&str]) -> Command {
        let mut command = axle_command(env!("CARGO_BIN_EXE_axle"), self.dir.path(), args);
        command
            .env_remove("AXLE_CACHE")
            .env_remove("API_URL")
            .env_remove("VITE_MODE")
            .env_remove("AXLE_TEST_SECRET")
            .env("AXLE_CACHE_DIR", self.cache.path());
        command
    }

    fn axle(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("the axle binary runs")
    }

    fn passed(&self, args: &[&str]) -> String {
        let output = self.axle(args);
        assert!(output.status.success(), "{}", stderr(&output));
        stdout(&output)
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.dir.path().join(file)).expect("the file is readable")
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }
}

fn cached(text: &str) -> Vec<&str> {
    let mut tasks: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("cached, replaying output"))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    tasks.sort_unstable();
    tasks
}

#[test]
fn replays_a_task_whose_inputs_did_not_change() {
    let setup = setup(None);
    let first = setup.passed(&["run", "build"]);
    assert_eq!(cached(&first), Vec::<&str>::new());
    let second = setup.passed(&["run", "build"]);
    assert_eq!(cached(&second), ["core#build", "docs#build", "web#build"]);
    assert!(second.contains("web#build   built web"), "{second}");
    assert!(second.contains(", all 3 from the cache"), "{second}");
}

#[test]
fn restores_outputs_exactly_as_the_task_made_them() {
    let setup = setup(None);
    setup.passed(&["run", "build"]);
    let made = [
        setup.read("packages/web/dist/out.txt"),
        setup.read("packages/web/dist/run.txt"),
    ];
    fs::remove_dir_all(setup.path().join("packages/web/dist")).expect("the outputs are removed");
    let again = setup.passed(&["run", "build"]);
    assert_eq!(cached(&again).len(), 3, "{again}");
    assert_eq!(
        [
            setup.read("packages/web/dist/out.txt"),
            setup.read("packages/web/dist/run.txt"),
        ],
        made
    );
}

#[test]
fn runs_a_changed_task_and_the_tasks_that_depend_on_it() {
    let setup = setup(None);
    setup.passed(&["run", "build"]);
    write(setup.path(), &[("packages/core/notes.md", "new")]);
    let text = setup.passed(&["run", "build"]);
    assert_eq!(cached(&text), ["docs#build"]);
    assert!(text.contains(", 1 from the cache"), "{text}");
}

#[test]
fn force_runs_everything_and_cache_modes_limit_the_cache() {
    let setup = setup(None);
    setup.passed(&["run", "build", "--cache", "local:r"]);
    assert_eq!(cached(&setup.passed(&["run", "build"])), Vec::<&str>::new());
    assert_eq!(
        cached(&setup.passed(&["run", "build", "--force"])),
        Vec::<&str>::new()
    );
    assert_eq!(
        cached(&setup.passed(&["run", "build", "--cache", "none"])),
        Vec::<&str>::new()
    );
    assert_eq!(
        cached(&setup.passed(&["run", "build", "--cache", "local:w"])),
        Vec::<&str>::new()
    );
    assert_eq!(cached(&setup.passed(&["run", "build"])).len(), 3);
    let wrong = setup.axle(&["run", "build", "--cache", "remote"]);
    assert_eq!(
        stderr(&wrong),
        "error: 'remote' isn't a value for --cache\nhint: Use local: and remote: with rw, r, w or off, such as local:rw,remote:r, or none.\n"
    );
}

#[test]
fn hides_or_shortens_cached_output_when_asked() {
    let setup = setup(None);
    setup.passed(&["run", "build"]);
    let new_only = setup.passed(&["run", "build", "--output-logs", "new-only"]);
    assert_eq!(cached(&new_only).len(), 3, "{new_only}");
    assert!(!new_only.contains("built web"), "{new_only}");
    let hashes = setup.passed(&["run", "build", "--output-logs", "hash-only"]);
    let lines = hashes
        .lines()
        .filter(|line| line.contains(" hash "))
        .count();
    assert_eq!(lines, 3, "{hashes}");
    assert!(!hashes.contains("built web"), "{hashes}");
}

#[test]
fn reports_cached_tasks_as_json_events() {
    let setup = setup(None);
    setup.passed(&["run", "core#build"]);
    let events = events(&setup.passed(&["run", "core#build", "--json"]));
    let kinds: Vec<&str> = events
        .iter()
        .filter_map(|event| event["event"].as_str())
        .collect();
    assert_eq!(kinds[..3], ["run-started", "task-started", "cache-hit"]);
    assert_eq!(kinds[kinds.len() - 2..], ["task-finished", "run-finished"]);
    assert!(
        kinds[3..kinds.len() - 2]
            .iter()
            .all(|kind| *kind == "output"),
        "{kinds:?}"
    );
    assert_eq!(events[1]["hash"].as_str().map(str::len), Some(64));
    let finished = events
        .iter()
        .find(|event| event["event"] == "task-finished")
        .expect("the task finished");
    assert_eq!(finished["status"], "cached");
    assert_eq!(events.last().expect("a last event")["cached"], 1);
}

#[test]
fn hides_unlisted_variables_and_hashes_listed_ones() {
    let setup = setup(None);
    let strict = setup
        .command(&["run", "core#build"])
        .env("AXLE_TEST_SECRET", "s3cret")
        .output()
        .expect("axle runs");
    assert!(!stdout(&strict).contains("s3cret"), "{}", stdout(&strict));
    let loose = setup
        .command(&["run", "core#build", "--env-mode", "loose", "--force"])
        .env("AXLE_TEST_SECRET", "s3cret")
        .output()
        .expect("axle runs");
    assert!(
        stdout(&loose).contains("secret is s3cret"),
        "{}",
        stdout(&loose)
    );
    let listed = setup_with_env();
    let run = |value: &str| {
        let output = listed
            .command(&["run", "core#build"])
            .env("API_URL", value)
            .output()
            .expect("axle runs");
        stdout(&output)
    };
    assert_eq!(cached(&run("one")), Vec::<&str>::new());
    assert_eq!(listed.read("packages/core/dist/out.txt"), "core one");
    assert_eq!(cached(&run("one")), ["core#build"]);
    assert_eq!(cached(&run("two")), Vec::<&str>::new());
    assert_eq!(listed.read("packages/core/dist/out.txt"), "core two");
}

fn setup_with_env() -> Setup {
    setup(Some("globalEnv = [\"API_URL\"]\n"))
}

#[test]
fn hashes_the_variables_of_the_frameworks_a_package_uses() {
    let setup = setup(None);
    let run = |value: &str| {
        let output = setup
            .command(&["run", "build"])
            .env("VITE_MODE", value)
            .output()
            .expect("axle runs");
        stdout(&output)
    };
    run("one");
    assert_eq!(cached(&run("two")), ["core#build", "docs#build"]);
}

#[test]
fn never_caches_a_task_with_cache_turned_off() {
    let setup = setup(Some("[tasks.build]\ncache = false\n"));
    setup.passed(&["run", "build"]);
    assert_eq!(cached(&setup.passed(&["run", "build"])), Vec::<&str>::new());
    let why = setup.passed(&["why", "miss", "web#build"]);
    assert_eq!(
        why,
        "web#build never comes from the cache, because axle.toml:2 sets cache = false for it.\n"
    );
}

#[test]
fn names_the_line_of_a_mistake_in_axle_toml() {
    let setup = setup(Some("[tasks.build]\noutptus = [\"dist/**\"]\n"));
    let output = setup.axle(&["run", "build"]);
    assert_eq!(output.status.code(), Some(1));
    let text = stderr(&output);
    assert!(
        text.starts_with(
            "error: axle.toml has a mistake at line 2, column 1: unknown field `outptus`"
        ),
        "{text}"
    );
}

#[test]
fn stores_only_the_declared_outputs() {
    let setup = setup(Some("[tasks.build]\noutputs = [\"dist/out.txt\"]\n"));
    setup.passed(&["run", "core#build"]);
    fs::remove_dir_all(setup.path().join("packages/core/dist")).expect("the outputs are removed");
    setup.passed(&["run", "core#build"]);
    assert!(setup.path().join("packages/core/dist/out.txt").exists());
    assert!(!setup.path().join("packages/core/dist/run.txt").exists());
}

#[test]
fn does_not_store_a_task_that_changes_its_own_inputs() {
    let setup = setup(None);
    write(
        setup.path(),
        &[(
            "packages/docs/build.js",
            "require(\"fs\").writeFileSync(\"generated.js\", String(Date.now()));\n",
        )],
    );
    let output = setup.axle(&["run", "docs#build"]);
    assert!(output.status.success());
    assert!(
        stderr(&output).contains("docs#build: it changed its own inputs, so its result isn't stored: packages/docs/generated.js"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn explains_a_change_reached_through_two_tasks_once() {
    let setup = setup(None);
    write(
        setup.path(),
        &[
            (
                "packages/app/package.json",
                r#"{ "name": "app", "scripts": { "build": "node build.js" }, "dependencies": { "core": "*", "web": "*" } }"#,
            ),
            ("packages/app/build.js", BUILD),
        ],
    );
    setup.passed(&["run", "build"]);
    write(setup.path(), &[("packages/core/build.js", "// changed")]);
    let text = setup.passed(&["why", "miss", "app#build"]);
    assert_eq!(
        text.matches("packages/core/build.js changed").count(),
        1,
        "{text}"
    );
}

#[test]
fn explains_why_a_task_missed() {
    let setup = setup_with_env();
    let first = setup
        .command(&["run", "build"])
        .env("API_URL", "one")
        .output()
        .expect("axle runs");
    assert!(first.status.success());
    let hit = setup
        .command(&["why", "miss", "web#build"])
        .env("API_URL", "one")
        .output()
        .expect("axle runs");
    assert_eq!(
        stdout(&hit),
        "web#build would come from the cache: nothing it depends on changed since its last cached run.\n"
    );
    write(setup.path(), &[("packages/core/build.js", "// changed")]);
    let why = setup
        .command(&["why", "miss", "web#build"])
        .env("API_URL", "two")
        .output()
        .expect("axle runs");
    let text = stdout(&why);
    let heading = text.lines().next().unwrap_or_default();
    assert!(
        heading.starts_with(
            "web#build will run because its inputs changed since its last cached run, "
        ) && heading.ends_with(':'),
        "{text}"
    );
    assert!(text.contains("\n  API_URL changed\n"), "{text}");
    assert!(
        text.contains("\n  packages/core/build.js changed, through core#build"),
        "{text}"
    );
    assert!(!text.contains("one") && !text.contains("two"), "{text}");
    let dev = setup.passed(&["why", "miss", "core#dev"]);
    assert_eq!(
        dev,
        "core#dev never comes from the cache, because dev is a long-running script.\n"
    );
    let unnamed = setup.axle(&["why", "miss", "build"]);
    assert_eq!(
        stderr(&unnamed),
        "error: build isn't one package's task\nhint: Name the package and the script, such as axle why miss web#build.\n"
    );
}

#[test]
fn shows_the_cache_and_cleans_it() {
    let setup = setup(None);
    setup.passed(&["run", "build"]);
    let status = setup.passed(&["cache", "status"]);
    assert!(status.contains("Entries:      3, "), "{status}");
    assert!(status.contains("above 10.0 GB"), "{status}");
    let clean = setup.passed(&["cache", "clean"]);
    assert!(clean.starts_with("Removed 3 entries from "), "{clean}");
    assert!(
        setup
            .passed(&["cache", "status"])
            .contains("Entries:      0, 0 bytes")
    );
    assert_eq!(cached(&setup.passed(&["run", "build"])), Vec::<&str>::new());
}

#[test]
fn shows_hashes_and_hits_in_a_dry_run() {
    let setup = setup(None);
    let status = |setup: &Setup| -> Vec<String> {
        let report: Value =
            serde_json::from_str(&setup.passed(&["run", "build", "--dry=json"])).expect("JSON");
        report["tasks"]
            .as_array()
            .expect("tasks")
            .iter()
            .map(|task| task["cache"].as_str().expect("a status").to_owned())
            .collect()
    };
    assert_eq!(status(&setup), ["miss", "miss", "miss"]);
    setup.passed(&["run", "build"]);
    assert_eq!(status(&setup), ["hit", "hit", "hit"]);
}

#[test]
fn says_when_each_task_last_ran_in_a_dry_run() {
    let setup = setup(None);
    let tasks = |setup: &Setup| -> Vec<Value> {
        let report: Value =
            serde_json::from_str(&setup.passed(&["run", "build", "--dry=json"])).expect("JSON");
        report["tasks"].as_array().expect("tasks").clone()
    };
    assert!(tasks(&setup).iter().all(|task| task["lastRun"].is_null()));
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("a time after 1970")
        .as_secs()
        * 1000;
    setup.passed(&["run", "build"]);
    for task in tasks(&setup) {
        let last = &task["lastRun"];
        assert_eq!(last["hash"], task["hash"], "{task}");
        assert!(last["at"].as_u64().expect("a time") >= before, "{task}");
        assert!(last["durationMs"].is_u64(), "{task}");
    }
}

#[test]
fn writes_a_report_without_variable_values() {
    let setup = setup_with_env();
    let report = || {
        let output = setup
            .command(&["run", "core#build", "--summarize"])
            .env("API_URL", "https://private.example")
            .output()
            .expect("axle runs");
        let text = stdout(&output);
        let (json, html) = text
            .lines()
            .find_map(|line| line.strip_prefix("Wrote a report of the run to "))
            .and_then(|line| line.strip_suffix('.'))
            .and_then(|line| line.split_once(", and a page that shows it to "))
            .expect("the report is named");
        assert_eq!(json.replace(".json", ".html"), html);
        let page = setup.read(html);
        assert!(page.contains("\"task\":\"core#build\""), "{page}");
        assert!(page.contains("<title>Axle run</title>"), "{page}");
        assert!(!page.contains("/* DATA */"), "{page}");
        setup.read(json)
    };
    let first = report();
    assert!(!first.contains("private.example"), "{first}");
    let first: Value = serde_json::from_str(&first).expect("the report is JSON");
    let task = &first["tasks"][0];
    assert_eq!(task["task"], "core#build");
    assert_eq!(task["status"], "passed");
    assert!(task["savedMs"].is_null(), "{task}");
    assert_eq!(task["inputs"]["env"], serde_json::json!(["API_URL"]));
    assert_eq!(first["title"], "axle run core#build");
    assert!(first["startedAt"].as_u64() <= first["finishedAt"].as_u64());
    assert!(task["startMs"].as_u64() <= task["endMs"].as_u64(), "{task}");
    let second: Value = serde_json::from_str(&report()).expect("the report is JSON");
    let task = &second["tasks"][0];
    assert_eq!(task["status"], "cached");
    assert!(task["savedMs"].is_u64(), "{task}");
    assert_eq!(setup.read(".axle/.gitignore"), "*\n");
}

#[test]
fn hashes_the_env_files_of_a_package_that_uses_a_framework() {
    let setup = setup(None);
    write(
        setup.path(),
        &[(".gitignore", "dist/\nnode_modules/\n.axle/\n.env*\n")],
    );
    setup.passed(&["run", "build"]);
    write(setup.path(), &[("packages/docs/.env.local", "MODE=one")]);
    assert_eq!(
        cached(&setup.passed(&["run", "build"])),
        ["core#build", "docs#build", "web#build"]
    );
    write(
        setup.path(),
        &[("packages/web/.env.local", "VITE_MODE=one")],
    );
    assert_eq!(
        cached(&setup.passed(&["run", "build"])),
        ["core#build", "docs#build"]
    );
}

#[test]
fn misses_only_the_task_whose_command_changed() {
    let setup = setup(None);
    setup.passed(&["run", "build"]);
    write(
        setup.path(),
        &[(
            "packages/docs/package.json",
            r#"{ "name": "docs", "scripts": { "build": "node build.js --verbose" } }"#,
        )],
    );
    assert_eq!(
        cached(&setup.passed(&["run", "build"])),
        ["core#build", "web#build"]
    );
}

#[test]
fn never_stores_files_a_task_writes_into_node_modules() {
    let setup = setup(None);
    write(
        setup.path(),
        &[(
            "packages/docs/build.js",
            "const fs = require(\"fs\");\nfor (const folder of [\"dist\", \"node_modules/.tool\"]) {\n    fs.mkdirSync(folder, { recursive: true });\n    fs.writeFileSync(folder + \"/out.txt\", \"built\");\n}\n",
        )],
    );
    setup.passed(&["run", "docs#build"]);
    fs::remove_dir_all(setup.path().join("packages/docs/dist")).expect("dist is removed");
    fs::remove_dir_all(setup.path().join("packages/docs/node_modules"))
        .expect("node_modules is removed");
    assert_eq!(
        cached(&setup.passed(&["run", "docs#build"])),
        ["docs#build"]
    );
    assert_eq!(setup.read("packages/docs/dist/out.txt"), "built");
    assert!(!setup.path().join("packages/docs/node_modules").exists());
}

const MET: &str = r#"const fs = require("fs");
const me = process.env.npm_lifecycle_event;
const other = me === "build" ? "test" : "build";
const running = "../../.axle/running/";
fs.mkdirSync(running, { recursive: true });
fs.mkdirSync("../../.axle/met", { recursive: true });
fs.writeFileSync(running + me, "");
const until = Date.now() + 10000;
let met = fs.existsSync(running + other);
while (!met && Date.now() < until) {
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 20);
    met = fs.existsSync(running + other);
}
fs.writeFileSync("../../.axle/met/" + me, String(met));
fs.rmSync(running + me);
"#;

fn overlap(toml: Option<&str>) -> bool {
    let setup = setup(toml);
    write(
        setup.path(),
        &[
            (
                "packages/core/package.json",
                r#"{ "name": "core", "scripts": { "build": "node met.js", "test": "node met.js" } }"#,
            ),
            ("packages/core/met.js", MET),
        ],
    );
    setup.passed(&["run", "core#build", "core#test", "--concurrency", "2"]);
    ["build", "test"]
        .iter()
        .any(|script| setup.read(&format!(".axle/met/{script}")) == "true")
}

#[test]
fn never_runs_two_tasks_of_one_package_at_once_while_finding_outputs() {
    assert!(!overlap(None));
}

#[test]
fn runs_two_tasks_of_one_package_side_by_side_once_outputs_are_declared() {
    assert!(overlap(Some(
        "[tasks.build]
outputs = []

[tasks.test]
outputs = []
"
    )));
}

#[test]
fn runs_without_the_cache_when_its_folder_cannot_be_made() {
    let setup = setup(None);
    let blocked = setup.cache.path().join("blocked");
    fs::write(&blocked, "a file, not a folder").expect("the file is written");
    let run = || {
        setup
            .command(&["run", "build"])
            .env("AXLE_CACHE_DIR", &blocked)
            .output()
            .expect("axle runs")
    };
    let first = run();
    assert!(first.status.success(), "{}", stderr(&first));
    assert!(
        stderr(&first).contains("can't be used: ")
            && stderr(&first).contains("so this run goes on without the cache"),
        "{}",
        stderr(&first)
    );
    assert_eq!(cached(&stdout(&run())), Vec::<&str>::new());
}

#[test]
fn hits_the_cache_from_a_copy_of_the_repository_in_another_folder() {
    let first = setup(None);
    let second = setup(None);
    let hashes = |setup: &Setup| -> Vec<String> {
        let report: Value =
            serde_json::from_str(&setup.passed(&["run", "build", "--dry=json"])).expect("JSON");
        report["tasks"]
            .as_array()
            .expect("tasks")
            .iter()
            .map(|task| task["hash"].as_str().expect("a hash").to_owned())
            .collect()
    };
    assert_eq!(hashes(&first), hashes(&second));
    first.passed(&["run", "build"]);
    let output = second
        .command(&["run", "build"])
        .env("AXLE_CACHE_DIR", first.cache.path())
        .output()
        .expect("the axle binary runs");
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        cached(&stdout(&output)),
        ["core#build", "docs#build", "web#build"]
    );
}
