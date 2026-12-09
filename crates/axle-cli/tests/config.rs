use std::fs;
use std::time::{Duration, Instant};

use axle_test_utils::{TempDir, axle, events, git_repo, printed, repo, stderr, stdout};
use serde_json::Value;

const PRINT: &str = "console.log(['printed', ...process.argv.slice(2), process.env.STAGE ?? ''].join(' ').trim())\n";
const HOOK: &str = r"
const fs = require('fs')
const [name, code] = process.argv.slice(2)
fs.appendFileSync('hooks.txt', `${name} ${process.env.AXLE_RUN_STATUS ?? ''}\n`)
process.exit(Number(code ?? 0))
";
const SERVE: &str = "console.log('starting')\nsetTimeout(() => console.log('listening'), 300)\nsetTimeout(() => {}, 60_000)\n";

fn monorepo(files: &[(&str, &str)]) -> TempDir {
    let mut all = vec![
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\nhooks.txt\n"),
        ("print.js", PRINT),
        ("hook.js", HOOK),
        (
            "packages/api/package.json",
            r#"{ "name": "api", "scripts": { "build": "node ../../print.js script" } }"#,
        ),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "dependencies": { "api": "*" } }"#,
        ),
    ];
    all.extend_from_slice(files);
    repo(&all)
}

#[test]
fn runs_configured_commands_with_their_arguments_variables_and_variants() {
    let dir = monorepo(&[
        ("axle.toml", "[tasks.build]\narguments = [\"from-root\"]\n"),
        (
            "packages/web/axle.toml",
            r#"[tasks.build]
command = "node ../../print.js"
arguments = ["...", "from-web"]
setEnv = { STAGE = "plain" }

[tasks.build.variants.dev]
setEnv = { STAGE = "dev" }
"#,
        ),
    ]);
    let output = axle!(dir.path(), &["run", "build", "--json", "--", "extra"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        printed(&output),
        [
            "printed script from-root extra",
            "printed from-root from-web extra plain"
        ]
    );
    let dev = axle!(dir.path(), &["run", "build", "--json", "--variant", "dev"]);
    assert_eq!(
        printed(&dev),
        ["printed script from-root", "printed from-root from-web dev"]
    );
    let unknown = axle!(dir.path(), &["run", "build", "--variant", "prod"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert_eq!(
        stderr(&unknown),
        "error: no selected task has a variant named prod; the variants are dev\n\
         hint: Choose one of these, or add the variant under [tasks.<name>.variants] in axle.toml.\n"
    );
}

#[test]
fn takes_run_settings_from_the_file_then_variables_then_flags() {
    let dir = monorepo(&[("axle.toml", "[run]\nconcurrency = 3\n")]);
    let concurrency = |args: &[&str], env: &[(&str, &str)]| {
        let mut all = vec!["run", "build", "--dry=json"];
        all.extend_from_slice(args);
        let output = axle!(dir.path(), &all, env);
        assert!(output.status.success(), "{}", stderr(&output));
        let report: Value = serde_json::from_str(&stdout(&output)).expect("JSON");
        report["concurrency"].as_u64().unwrap_or_default()
    };
    assert_eq!(concurrency(&[], &[]), 3);
    assert_eq!(concurrency(&[], &[("AXLE_CONCURRENCY", "2")]), 2);
    assert_eq!(
        concurrency(&["--concurrency", "1"], &[("AXLE_CONCURRENCY", "2")]),
        1
    );
    let wrong = axle!(
        dir.path(),
        &["run", "build"],
        &[("AXLE_CONCURRENCY", "lots")]
    );
    assert_eq!(
        stderr(&wrong),
        "error: 'lots' in AXLE_CONCURRENCY isn't a value for --concurrency\nhint: Use a number such as 4, or a share such as 50%.\n"
    );
    let continued = axle!(
        dir.path(),
        &["run", "build"],
        &[("AXLE_CONTINUE", "sometimes")]
    );
    assert!(
        stderr(&continued).starts_with("error: 'sometimes' in AXLE_CONTINUE isn't a value for --continue\nhint: Use one of: never, always, dependencies-successful.\n"),
        "{}",
        stderr(&continued)
    );
}

#[test]
fn runs_hooks_before_and_after_the_run() {
    let dir = monorepo(&[(
        "axle.toml",
        "[hooks]\nbefore = [\"node hook.js before\"]\nafter = [\"node hook.js after\", \"node hook.js broken 2\"]\n",
    )]);
    let output = axle!(dir.path(), &["run", "build"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        fs::read_to_string(dir.path().join("hooks.txt")).expect("the hooks ran"),
        "before \nafter passed\nbroken passed\n"
    );
    assert!(
        stderr(&output)
            .contains("warning: the after hook \"node hook.js broken 2\" failed with exit code 2"),
        "{}",
        stderr(&output)
    );
    fs::write(
        dir.path().join("axle.toml"),
        "[hooks]\nbefore = [\"node hook.js login 4\"]\nafter = [\"node hook.js after\"]\n",
    )
    .expect("the file is written");
    let failed = axle!(dir.path(), &["run", "build"]);
    assert_eq!(failed.status.code(), Some(4));
    assert!(
        stderr(&failed).starts_with("error: the before hook \"node hook.js login 4\" failed with exit code 4, so no task ran\n"),
        "{}",
        stderr(&failed)
    );
    assert!(!stdout(&failed).contains("printed"));
    fs::remove_file(dir.path().join("hooks.txt")).expect("the hooks wrote a file");
    fs::write(
        dir.path().join("axle.toml"),
        "[hooks]\nbefore = [\"node hook.js before\"]\n",
    )
    .expect("the file is written");
    let dry = axle!(dir.path(), &["run", "build", "--dry"]);
    assert!(dry.status.success(), "{}", stderr(&dry));
    assert!(!dir.path().join("hooks.txt").exists());
}

#[test]
fn starts_a_persistent_task_and_runs_what_waits_for_it_once_it_is_ready() {
    let dir = monorepo(&[
        ("serve.js", SERVE),
        (
            "packages/api/axle.toml",
            "[tasks.dev]\ncommand = \"node ../../serve.js\"\nready = { log = \"listening\", timeout = 30 }\n",
        ),
        (
            "packages/web/axle.toml",
            "[tasks.e2e]\ncommand = \"node ../../print.js e2e\"\ndependsOn = [\"api#dev\"]\nexclusive = true\n",
        ),
    ]);
    let started = Instant::now();
    let output = axle!(dir.path(), &["run", "e2e", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(started.elapsed() < Duration::from_secs(25));
    let found = events(&stdout(&output));
    let order: Vec<String> = found
        .iter()
        .filter_map(|event| match event["event"].as_str() {
            Some("task-ready" | "task-finished") => Some(format!(
                "{} {}",
                event["event"].as_str().unwrap_or_default(),
                event["task"].as_str().unwrap_or_default()
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        order,
        [
            "task-ready api#dev",
            "task-finished web#e2e",
            "task-finished api#dev"
        ]
    );
    let last = found.last().expect("a last event");
    assert_eq!(
        (&last["passed"], &last["failed"]),
        (&Value::from(2), &Value::from(0))
    );
}

#[test]
fn refuses_to_wait_for_a_persistent_task_that_never_says_it_is_ready() {
    let dir = monorepo(&[
        (
            "packages/web/axle.toml",
            "[tasks.e2e]\ncommand = \"node ../../print.js\"\ndependsOn = [\"api#dev\"]\n\n[tasks.dev]\ncommand = \"node ../../print.js\"\n",
        ),
        (
            "packages/api/axle.toml",
            "[tasks.dev]\ncommand = \"node ../../print.js\"\n",
        ),
    ]);
    let output = axle!(dir.path(), &["run", "e2e"]);
    assert_eq!(
        stderr(&output),
        "error: web#e2e waits for api#dev, which runs until stopped and has no ready check, so it would wait forever\n\
         hint: Give api#dev a ready check in axle.toml, such as ready = { port = 3000 }, or list it under with instead of dependsOn if nothing needs to wait for it.\n"
    );
}

#[test]
fn shows_each_setting_of_a_package_and_where_it_came_from() {
    let dir = monorepo(&[
        (
            "axle.toml",
            "[tasks.build]\noutputs = [\"dist/**\"]\ncache = false\ndescription = \"Builds the package\"\n",
        ),
        (
            "packages/api/axle.toml",
            "[tasks.build]\noutputs = [\"...\", \"types/**\"]\n\n[tasks.build.variants.dev]\narguments = [\"--dev\"]\n",
        ),
    ]);
    let output = axle!(dir.path(), &["show", "api"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let lines: Vec<String> = stdout(&output)
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(
        lines,
        [
            "api (packages/api), an npm package",
            "",
            "build",
            "description Builds the package axle.toml:4",
            "command node ../../print.js script package.json",
            "dependsOn ^build default",
            "outputs dist/**, types/** packages/api/axle.toml:2, adds to axle.toml:2",
            "cache false axle.toml:3",
            "persistent false default",
            "variants dev packages/api/axle.toml:4",
        ]
    );
    let json = axle!(dir.path(), &["show", "api", "--json"]);
    let report: Value = serde_json::from_str(&stdout(&json)).expect("JSON");
    let build = &report["tasks"]["build"];
    assert_eq!(build["script"], "node ../../print.js script");
    assert_eq!(build["outputs"]["from"], "packages/api/axle.toml:2");
    assert_eq!(build["outputs"]["addsTo"][0], "axle.toml:2");
    assert_eq!(build["cache"]["value"], false);
    assert_eq!(build["description"]["value"], "Builds the package");
    assert_eq!(build["description"]["from"], "axle.toml:4");
    let listed = axle!(dir.path(), &["list", "--tasks", "build", "--filter", "api"]);
    assert_eq!(
        stdout(&listed),
        "api#build  node ../../print.js script\n           Builds the package\n"
    );
    let unknown = axle!(dir.path(), &["show", "apu"]);
    assert_eq!(
        stderr(&unknown),
        "error: there is no package named apu\nhint: Did you mean api?\n"
    );
}

#[test]
fn shows_that_a_persistent_task_is_never_cached() {
    let dir = monorepo(&[(
        "packages/web/package.json",
        r#"{ "name": "web", "scripts": { "dev": "node server.js" } }"#,
    )]);
    let output = axle!(dir.path(), &["show", "web"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let lines: Vec<String> = stdout(&output)
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    assert!(
        lines.contains(&"cache never, as a persistent task default".to_owned()),
        "{lines:?}"
    );
}

#[test]
fn names_the_file_and_line_of_a_mistake_in_a_package_file() {
    let dir = monorepo(&[("packages/web/axle.toml", "[tasks.build]\ncahce = false\n")]);
    let output = axle!(dir.path(), &["run", "build"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).starts_with(
            "error: packages/web/axle.toml has a mistake at line 2, column 1: unknown field `cahce`, did you mean `cache`?\n"
        ),
        "{}",
        stderr(&output)
    );
}

#[test]
fn never_hides_a_folder_that_held_files_before_the_cache() {
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "solo", "scripts": { "build": "node print.js" } }"#,
        ),
        ("print.js", PRINT),
        (".gitignore", "node_modules/\n"),
        ("notes/today.md", "Remember the milk.\n"),
        ("axle.toml", "[cache]\ndir = \"notes\"\n"),
    ]);
    let output = axle!(dir.path(), &["run", "build"], &[("AXLE_CACHE", "")]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!dir.path().join("notes/.gitignore").exists());
}

#[test]
fn keeps_the_cache_where_axle_toml_says_and_shows_where_its_limits_came_from() {
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "solo", "scripts": { "build": "node print.js" } }"#,
        ),
        ("print.js", PRINT),
        (".gitignore", "node_modules/\n"),
        (
            "axle.toml",
            "[cache]\ndir = \".axle/cache\"\nmaxAge = \"7d\"\n",
        ),
    ]);
    let output = axle!(dir.path(), &["run", "build"], &[("AXLE_CACHE", "")]);
    assert!(output.status.success(), "{}", stderr(&output));
    let folder = dir.path().join(".axle/cache");
    assert_eq!(
        fs::read_to_string(folder.join(".gitignore")).expect("the cache is ignored"),
        "*\n"
    );
    assert!(folder.join("entries").is_dir());
    let again = axle!(dir.path(), &["run", "build"], &[("AXLE_CACHE", "")]);
    assert!(
        stdout(&again).contains("from the cache"),
        "{}",
        stdout(&again)
    );
    let status = axle!(dir.path(), &["cache", "status"]);
    let text: String = stdout(&status)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        text.contains("entries unused for 7 days are removed (axle.toml:3), then the least recently used above 10.0 GB (default)"),
        "{text}"
    );
    assert!(text.contains("(axle.toml:2)"), "{text}");
    let variable = axle!(
        dir.path(),
        &["cache", "status"],
        &[("AXLE_CACHE_MAX_SIZE", "500MB")]
    );
    assert!(
        stdout(&variable).contains("500.0 MB (AXLE_CACHE_MAX_SIZE)"),
        "{}",
        stdout(&variable)
    );
}
