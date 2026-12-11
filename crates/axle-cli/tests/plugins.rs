use std::fs;
use std::path::Path;

use axle_test_utils::{
    Server, TempDir, axle, copy, events, git_repo, plugin, plugin_starts, repo, statuses, stderr,
    stdout, tarball, write,
};
use serde_json::{Value, json};

const PRINT: &str = "console.log(['printed', ...process.argv.slice(2)].join(' '))\n";

fn source(name: &str) -> String {
    plugin(name).display().to_string().replace('\\', "/")
}

fn service(version: &str) -> String {
    format!(
        r#"{{ "name": "api", "dependsOn": ["web"], "lockfile": [{{ "name": "fastapi", "version": "{version}" }}], "tasks": {{ "build": "node ../../print.js api" }} }}"#
    )
}

fn repository(plugin: &str) -> TempDir {
    configured(plugin, "", &service("0.135.1"))
}

fn configured(plugin: &str, settings: &str, service: &str) -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        ("print.js", PRINT),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "node ../../print.js web" } }"#,
        ),
        (
            "axle.toml",
            &format!(
                "[plugins.{plugin}]\nsource = \"{}\"\n{settings}\n[tasks.build]\noutputs = [\"dist/**\"]\n",
                source(plugin)
            ),
        ),
        ("services/api/service.json", service),
    ])
}

#[test]
fn warns_about_settings_the_plugin_doesnt_list() {
    let dir = configured(
        "services",
        "format = \"json\"\nfromat = \"junit\"\n",
        &service("0.135.1"),
    );
    let listed = axle!(dir.path(), &["list"]);
    assert!(listed.status.success(), "{}", stderr(&listed));
    assert!(
        !stderr(&listed).contains("no setting named"),
        "{}",
        stderr(&listed)
    );

    let copied = dir.path().join("plugin");
    fs::create_dir_all(&copied).expect("a folder");
    copy(&plugin("services"), &copied);
    let manifest = copied.join("axle-plugin.toml");
    let text = fs::read_to_string(&manifest).expect("the manifest");
    fs::write(&manifest, format!("{text}settings = [\"format\"]\n")).expect("written");
    let config = fs::read_to_string(dir.path().join("axle.toml")).expect("axle.toml");
    fs::write(
        dir.path().join("axle.toml"),
        config.replace(&source("services"), "plugin"),
    )
    .expect("written");
    let listed = axle!(dir.path(), &["list"]);
    assert!(listed.status.success(), "{}", stderr(&listed));
    let printed = stderr(&listed);
    assert!(
        printed.contains("the plugin services has no setting named fromat, so it's ignored"),
        "{printed}"
    );
    assert!(!printed.contains("named format"), "{printed}");
    assert!(
        printed.contains("the plugin's settings are `format`"),
        "{printed}"
    );
}

#[test]
fn lists_the_projects_a_plugin_finds_with_their_tasks() {
    let dir = repository("services");
    let listed = axle!(dir.path(), &["list", "--json"]);
    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    let listed: Value = serde_json::from_str(&stdout(&listed)).expect("JSON");
    let api = listed["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .find(|package| package["name"] == "api")
        .expect("the plugin's project is listed");
    assert_eq!(
        (&api["path"], &api["kind"], &api["dependencies"]),
        (&json!("services/api"), &json!("plugin"), &json!(["web"]))
    );
    assert_eq!(api["tasks"][0]["command"], "node ../../print.js api");
    let text = stdout(&axle!(dir.path(), &["list"]));
    assert!(
        text.contains("Axle found 1 package and 1 project in "),
        "{text}"
    );
    assert!(
        text.contains("api (project from the plugin services)\n"),
        "{text}"
    );
    let shown = stdout(&axle!(dir.path(), &["show", "api"]));
    assert!(
        shown.starts_with("api (services/api), a project from the plugin services\n"),
        "{shown}"
    );
    assert!(shown.contains("plugin services"), "{shown}");
    assert!(shown.contains("dist/**"), "{shown}");
    assert_eq!(plugin_starts(dir.path()), 1);
}

#[test]
fn builds_a_plugin_project_after_what_it_depends_on_and_caches_it() {
    let dir = repository("services");
    let cache = dir.path().join(".axle/cache");
    let cache = cache.to_str().unwrap_or_default();
    let settings = [("AXLE_CACHE", "local:rw"), ("AXLE_CACHE_DIR", cache)];
    let first = axle!(dir.path(), &["run", "build", "--json"], &settings);
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    assert_eq!(
        statuses(&first),
        [
            ("web#build".to_owned(), "passed".to_owned()),
            ("api#build".to_owned(), "passed".to_owned()),
        ]
    );
    let second = axle!(dir.path(), &["run", "build", "--json"], &settings);
    assert_eq!(
        statuses(&second),
        [
            ("web#build".to_owned(), "cached".to_owned()),
            ("api#build".to_owned(), "cached".to_owned()),
        ]
    );
    assert_eq!(plugin_starts(dir.path()), 1);
    write(
        dir.path(),
        &[("services/api/service.json", &service("0.136.0"))],
    );
    let third = axle!(dir.path(), &["run", "build", "--json"], &settings);
    assert_eq!(
        statuses(&third),
        [
            ("web#build".to_owned(), "cached".to_owned()),
            ("api#build".to_owned(), "passed".to_owned()),
        ]
    );
    assert_eq!(plugin_starts(dir.path()), 2);
}

#[test]
fn stops_with_the_plugins_own_words_when_it_fails() {
    let dir = repository("crashes");
    let output = axle!(dir.path(), &["run", "build"]);
    assert_eq!(output.status.code(), Some(1));
    let text = stderr(&output);
    assert!(
        text.contains("the plugin crashes stopped while starting"),
        "{text}"
    );
    assert!(text.contains("Traceback: something broke"), "{text}");
}

const CARRIED_ON: &str = "Axle carried on without the plugin crashes, so its projects and tasks are missing: the plugin crashes stopped while starting";

#[test]
fn reads_the_repository_without_a_broken_plugin_but_runs_nothing_without_it() {
    let dir = repository("crashes");
    let reading: [&[&str]; 5] = [
        &["list"],
        &["list", "--json"],
        &["graph", "--format", "json"],
        &["show", "web"],
        &["cache", "status"],
    ];
    for args in reading {
        let output = axle!(dir.path(), args);
        let text = stderr(&output);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {text}");
        assert!(text.contains(CARRIED_ON), "{args:?}: {text}");
        assert!(text.contains("Traceback: something broke"), "{text}");
    }
    assert!(
        stdout(&axle!(dir.path(), &["list"])).contains("web"),
        "the other packages are listed"
    );
    let stopping: [&[&str]; 9] = [
        &["run", "build"],
        &["watch", "build"],
        &["affected"],
        &["list", "--affected"],
        &["graph", "--affected"],
        &["boundaries"],
        &["sync", "--check"],
        &["prune", "web"],
        &["release", "--dry-run"],
    ];
    for args in stopping {
        let output = axle!(dir.path(), args);
        let text = stderr(&output);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {text}");
        assert!(
            text.contains("the plugin crashes stopped while starting"),
            "{args:?}: {text}"
        );
        assert!(!text.contains("carried on"), "{args:?}: {text}");
    }
}

#[test]
fn carries_on_without_a_plugin_whose_project_takes_a_packages_name() {
    let dir = configured("services", "", r#"{ "name": "web" }"#);
    let output = axle!(dir.path(), &["list", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains(
            "Axle carried on without the plugin services, so its projects and tasks are missing: the plugin services found a project web"
        ),
        "{}",
        stderr(&output)
    );
    let listed: Value = serde_json::from_str(&stdout(&output)).expect("JSON");
    assert_eq!(listed["packages"].as_array().map(Vec::len), Some(1));
}

fn tidy(settings: &str) -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        ("packages/web/package.json", r#"{ "name": "web" }"#),
        ("packages/web/axle.toml", "tags = [\"type:app\"]\n"),
        ("packages/ui/package.json", r#"{ "name": "ui" }"#),
        ("packages/ui/README.md", "# ui\n"),
        (
            "axle.toml",
            &format!(
                "[plugins.tidy]\nsource = \"{}\"\n{settings}",
                source("tidy")
            ),
        ),
    ])
}

#[test]
fn syncs_the_files_a_plugin_wants_and_checks_they_are_current() {
    let dir = tidy("");
    let check = axle!(dir.path(), &["sync", "--check"]);
    assert_eq!(check.status.code(), Some(1));
    assert!(
        stderr(&check).contains("these files are out of date: PROJECTS.md"),
        "{}",
        stderr(&check)
    );
    let dry = axle!(dir.path(), &["sync", "--dry-run"]);
    assert_eq!(dry.status.code(), Some(0), "{}", stderr(&dry));
    assert!(
        stdout(&dry).contains("+++ b/PROJECTS.md\n@@ -0,0 +1,2 @@\n+ui packages/ui package\n+web packages/web package type:app\n"),
        "{}",
        stdout(&dry)
    );
    assert!(!dir.path().join("PROJECTS.md").exists());
    let synced = axle!(dir.path(), &["sync"]);
    assert_eq!(synced.status.code(), Some(0), "{}", stderr(&synced));
    assert_eq!(
        fs::read_to_string(dir.path().join("PROJECTS.md")).expect("written"),
        "ui packages/ui package\nweb packages/web package type:app\n"
    );
    let again = axle!(dir.path(), &["sync", "--check"]);
    assert_eq!(again.status.code(), Some(0), "{}", stderr(&again));
    assert_eq!(stdout(&again).trim(), "Nothing to change.");
}

#[test]
fn refuses_to_sync_a_file_outside_the_repository_or_in_git() {
    for path in [
        "../outside.md",
        "/etc/outside.md",
        ".git/hooks/pre-commit",
        "docs/../../x",
    ] {
        let dir = tidy(&format!("path = \"{path}\"\n"));
        let output = axle!(dir.path(), &["sync"]);
        assert_eq!(output.status.code(), Some(1), "{path}");
        assert!(
            stderr(&output).contains(&format!(
                "the plugin tidy answered with a mistake while syncing files: {path} isn't a file inside the repository, or it's inside .git"
            )),
            "{}",
            stderr(&output)
        );
        assert!(!dir.path().join(".git/hooks/pre-commit").exists());
    }
}

#[test]
fn stops_when_typescript_references_and_a_plugin_want_the_same_file() {
    let dir =
        tidy("path = \"packages/web/tsconfig.json\"\n\n[sync]\ntypescriptReferences = true\n");
    write(
        dir.path(),
        &[
            (
                "packages/web/package.json",
                r#"{ "name": "web", "dependencies": { "ui": "*" } }"#,
            ),
            ("packages/web/tsconfig.json", "{}\n"),
            ("packages/ui/tsconfig.json", "{}\n"),
        ],
    );
    let output = axle!(dir.path(), &["sync"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("typescriptReferences under [sync] and the plugin tidy both want to write packages/web/tsconfig.json"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn reports_a_plugins_rule_violations_with_boundaries() {
    let dir = tidy("");
    let output = axle!(dir.path(), &["boundaries"]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    let errors = stderr(&output);
    assert!(
        errors.contains("error: packages/web/README.md: has no README.md (tidy/readme)"),
        "{errors}"
    );
    assert!(
        errors.contains("Fix it, or change the rule readme under [plugins.tidy] in axle.toml."),
        "{errors}"
    );
    assert!(
        stdout(&output).contains("1 problem in 2 projects"),
        "{}",
        stdout(&output)
    );
    let json = axle!(dir.path(), &["boundaries", "--json"]);
    let found: Value = serde_json::from_str(&stdout(&json)).expect("JSON");
    assert_eq!(
        found["problems"],
        json!([{
            "code": "plugin-rule-broken",
            "severity": "error",
            "plugin": "tidy",
            "rule": "readme",
            "project": "web",
            "file": "packages/web/README.md",
            "line": null,
            "message": "packages/web/README.md: has no README.md (tidy/readme)",
            "hint": "Fix it, or change the rule readme under [plugins.tidy] in axle.toml.",
        }])
    );
    let filtered = axle!(dir.path(), &["boundaries", "--filter", "ui"]);
    assert_eq!(filtered.status.code(), Some(0), "{}", stderr(&filtered));
    write(dir.path(), &[("packages/web/README.md", "# web\n")]);
    let fixed = axle!(dir.path(), &["boundaries"]);
    assert_eq!(fixed.status.code(), Some(0), "{}", stderr(&fixed));
}

#[test]
fn passes_with_warnings_from_a_plugins_rules() {
    let dir = tidy("severity = \"warning\"\nline = true\n");
    let output = axle!(dir.path(), &["boundaries"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let text = stderr(&output);
    assert!(
        text.contains("warning: packages/web/README.md: has no README.md (tidy/readme)"),
        "{text}"
    );
    assert!(
        text.contains("error: axle.toml:1: is too long (tidy/line)"),
        "{text}"
    );
    assert!(
        stdout(&output).contains("1 problem and 1 warning in 2 projects"),
        "{}",
        stdout(&output)
    );
    let warned = tidy("severity = \"warning\"\n");
    let output = axle!(warned.path(), &["boundaries"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("No problems and 1 warning in 2 projects"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn refuses_a_rule_violation_for_a_project_axle_doesnt_know() {
    let dir = tidy("project = \"ghost\"\n");
    let output = axle!(dir.path(), &["boundaries"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("the plugin tidy answered with a mistake while checking the repository: the rule readme names ghost, a project Axle doesn't know"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn refuses_a_plugin_project_that_takes_a_packages_name() {
    let dir = repository("services");
    write(
        dir.path(),
        &[("services/api/service.json", r#"{ "name": "web" }"#)],
    );
    let output = axle!(dir.path(), &["run", "build"]);
    assert_eq!(output.status.code(), Some(1));
    let text = stderr(&output);
    assert!(
        text.contains(
            "the plugin services found a project web, but another project already has that name"
        ),
        "{text}"
    );
}

fn listed(dir: &TempDir) -> Value {
    let output = axle!(dir.path(), &["list", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    serde_json::from_str(&stdout(&output)).expect("JSON")
}

fn dependencies(listed: &Value, name: &str) -> Value {
    listed["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .find(|package| package["name"] == name)
        .map(|package| package["dependencies"].clone())
        .expect("the package is listed")
}

#[test]
fn adds_the_dependencies_a_plugin_finds() {
    let dir = configured(
        "services",
        "",
        r#"{ "name": "api", "usedBy": ["web"], "tasks": { "build": "node ../../print.js api" } }"#,
    );
    assert_eq!(dependencies(&listed(&dir), "web"), json!(["api"]));
}

#[test]
fn finds_dependencies_in_imports_when_asked() {
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        ("packages/ui/package.json", r#"{ "name": "@acme/ui" }"#),
        ("packages/ui/src/button.ts", "export const button = 1\n"),
        (
            "packages/icons/package.json",
            r#"{ "name": "@acme/icons" }"#,
        ),
        ("packages/web/package.json", r#"{ "name": "web" }"#),
        (
            "packages/web/src/app.ts",
            "import { button } from '@acme/ui/button'\nimport '../../icons/src/star.svg'\nimport 'react'\n",
        ),
    ]);
    assert_eq!(dependencies(&listed(&dir), "web"), json!([]));
    write(dir.path(), &[("axle.toml", "scanImports = true\n")]);
    assert_eq!(
        dependencies(&listed(&dir), "web"),
        json!(["@acme/ui", "@acme/icons"])
    );
    write(
        dir.path(),
        &[(
            "packages/web/axle.toml",
            "implicitDependencies = [\"!@acme/icons\"]\n",
        )],
    );
    assert_eq!(dependencies(&listed(&dir), "web"), json!(["@acme/ui"]));
    write(
        dir.path(),
        &[
            ("packages/web/axle.toml", ""),
            (
                "axle.toml",
                "scanImports = true\n\n[boundaries]\nignoreImports = [\"@acme/ui/*\"]\n",
            ),
        ],
    );
    assert_eq!(dependencies(&listed(&dir), "web"), json!(["@acme/icons"]));
}

fn report(dir: &TempDir, name: &str) -> Value {
    let text = fs::read_to_string(dir.path().join(".axle/reports").join(name))
        .expect("the plugin wrote its report");
    serde_json::from_str(&text).expect("the report is JSON")
}

#[test]
fn builds_with_a_plugin_made_with_the_typescript_kit() {
    let dir = repository("kit");
    let run = axle!(dir.path(), &["run", "build", "--json"]);
    assert_eq!(run.status.code(), Some(0), "{}", stderr(&run));
    assert_eq!(
        statuses(&run),
        [
            ("web#build".to_owned(), "passed".to_owned()),
            ("api#build".to_owned(), "passed".to_owned()),
        ]
    );
    let after: Value = serde_json::from_str(
        &fs::read_to_string(dir.path().join(".axle/kit-after.json")).expect("the hook ran"),
    )
    .expect("JSON");
    assert_eq!(
        (&after["tasks"], &after["status"]),
        (&json!(["web#build", "api#build"]), &json!("passed"))
    );
}

#[test]
fn tells_a_plugin_about_the_run_and_runs_its_hooks() {
    let dir = repository("reports");
    let output = axle!(dir.path(), &["run", "build", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(report(&dir, "before.json"), json!(["web#build"]));
    let events = report(&dir, "events.json");
    let events = events.as_array().expect("events");
    assert_eq!(events.first(), Some(&json!("run-started")));
    assert!(events.contains(&json!("task-finished")), "{events:?}");
    let after = report(&dir, "after.json");
    assert_eq!(after["status"], "passed");
    assert_eq!(after["results"][0]["task"], "web#build");
    assert_eq!(after["results"][0]["status"], "passed");
}

#[test]
fn stops_the_run_when_a_plugins_before_hook_fails() {
    let dir = configured("reports", "refuse = true\n", &service("0.135.1"));
    let output = axle!(dir.path(), &["run", "build"]);
    assert_eq!(output.status.code(), Some(1));
    let text = stderr(&output);
    assert!(
        text.contains(
            "the plugin reports failed while running its before hook: the deploy window is closed"
        ),
        "{text}"
    );
    assert!(
        !stdout(&output).contains("printed web"),
        "{}",
        stdout(&output)
    );
}

fn plain() -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        ("print.js", PRINT),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "node ../../print.js web" } }"#,
        ),
        (
            "axle.toml",
            "# Settings for Axle\nglobalEnv = [\"API_URL\"]\n",
        ),
        ("services/api/service.json", &service("0.135.1")),
        (
            "tools/reports/axle-plugin.toml",
            "name = \"reports\"\nprotocol = 1\ncommand = [\"node\", \"index.mjs\"]\n",
        ),
    ])
}

#[test]
fn keeps_a_plugin_folder_outside_the_repository_as_given() {
    let dir = plain();
    let outside = repo(&[]);
    copy(&dir.path().join("tools/reports"), outside.path());
    let given = outside.path().to_string_lossy().into_owned();
    let output = axle!(dir.path(), &["add", &given]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = fs::read_to_string(dir.path().join("axle.toml")).expect("axle.toml");
    assert!(
        text.contains(&format!("source = {:?}", given.replace('\\', "/"))),
        "{text}"
    );
}

#[test]
fn adds_a_plugin_from_a_folder_keeping_the_file_as_it_was() {
    let dir = plain();
    let output = axle!(dir.path(), &["add", "./tools/reports"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Added the plugin reports from ./tools/reports to axle.toml."),
        "{}",
        stdout(&output)
    );
    let text = fs::read_to_string(dir.path().join("axle.toml")).expect("axle.toml");
    assert_eq!(
        text,
        "# Settings for Axle\nglobalEnv = [\"API_URL\"]\n\n[plugins.reports]\nsource = \"./tools/reports\"\n"
    );
    let again = axle!(dir.path(), &["add", "./tools/reports"]);
    assert_eq!(again.status.code(), Some(1));
    assert!(
        stderr(&again).contains("axle.toml already has a plugin named reports"),
        "{}",
        stderr(&again)
    );
    let unknown = axle!(dir.path(), &["add", "cobol"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(
        stderr(&unknown).contains("there's no plugin named cobol"),
        "{}",
        stderr(&unknown)
    );
}

#[test]
fn adds_several_plugins_in_one_go_until_one_fails() {
    let dir = plain();
    let renamed = axle!(
        dir.path(),
        &["add", "./tools/reports", "cobol", "--name", "mine"]
    );
    assert_eq!(renamed.status.code(), Some(1));
    assert!(
        stderr(&renamed).contains("--name renames one plugin, and you're adding several"),
        "{}",
        stderr(&renamed)
    );
    let output = axle!(dir.path(), &["add", "./tools/reports", "cobol"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("there's no plugin named cobol"),
        "{}",
        stderr(&output)
    );
    let text = fs::read_to_string(dir.path().join("axle.toml")).expect("axle.toml");
    assert!(text.contains("[plugins.reports]"), "{text}");
}

#[test]
fn keeps_the_schema_line_first_when_adding_a_plugin() {
    let dir = plain();
    let schema = "#:schema ./node_modules/@axle-rs/axle/axle.schema.json\n";
    fs::write(dir.path().join("axle.toml"), schema).expect("axle.toml is written");
    let output = axle!(dir.path(), &["add", "./tools/reports"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        fs::read_to_string(dir.path().join("axle.toml")).expect("axle.toml"),
        format!("{schema}\n[plugins.reports]\nsource = \"./tools/reports\"\n")
    );
}

#[test]
fn adds_a_downloaded_plugin_with_its_hash_and_refuses_one_that_changed() {
    let dir = plain();
    let store = TempDir::new().expect("a folder for the store");
    let cache = store.path().to_str().unwrap_or_default();
    let settings = [("AXLE_CACHE_DIR", cache)];
    let index = fs::read_to_string(plugin("services").join("index.mjs")).expect("the plugin");
    let packed = repo(&[
        (
            "axle-plugin.toml",
            &fs::read_to_string(plugin("services").join("axle-plugin.toml")).expect("the manifest"),
        ),
        ("index.mjs", &index.replace("../serve.mjs", "./serve.mjs")),
        (
            "serve.mjs",
            &fs::read_to_string(plugin("serve.mjs")).expect("the helper"),
        ),
    ]);
    let server = Server::start(vec![(
        "/services.tar.gz".to_owned(),
        tarball(packed.path(), "services"),
    )]);
    let url = format!("{}/services.tar.gz", server.url);
    let added = axle!(dir.path(), &["add", &url], &settings);
    assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));
    let text = fs::read_to_string(dir.path().join("axle.toml")).expect("axle.toml");
    assert!(
        text.contains(&format!(
            "[plugins.services]\nsource = \"{url}\"\nhash = \"sha256-"
        )),
        "{text}"
    );
    let listed = axle!(dir.path(), &["list"], &settings);
    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    assert!(
        stdout(&listed).contains("api (project from the plugin services)"),
        "{}",
        stdout(&listed)
    );
    assert_eq!(server.hits("/services.tar.gz"), 1);
    let used: Value =
        serde_json::from_str(&stdout(&axle!(dir.path(), &["plugins", "--json"]))).expect("JSON");
    assert_eq!(used["used"][0]["name"], "services");
    let wrong = format!("sha256-{}", "0".repeat(64));
    let start = text.find("sha256-").expect("a hash");
    let changed = format!("{}{wrong}\"\n", &text[..start]);
    write(dir.path(), &[("axle.toml", &changed)]);
    let refused = axle!(dir.path(), &["run", "build"], &settings);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        stderr(&refused).contains("but axle.toml expects sha256-000"),
        "{}",
        stderr(&refused)
    );
}

const PYTHON_LOCK: &str = r#"version = 1
requires-python = ">=3.12"

[manifest]
members = ["api", "core"]

[[package]]
name = "api"
version = "0.1.0"
source = { virtual = "api" }
dependencies = [{ name = "core" }, { name = "fastapi" }]

[[package]]
name = "core"
version = "0.1.0"
source = { editable = "core" }
dependencies = [{ name = "pydantic" }]

[[package]]
name = "fastapi"
version = "0.135.1"
source = { registry = "https://pypi.org/simple" }

[[package]]
name = "pydantic"
version = "2.13.0"
source = { registry = "https://pypi.org/simple" }
"#;

fn python_plugin() -> TempDir {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/python");
    let modules = fs::read_dir(folder.join("axle_plugin_python"))
        .expect("the plugin's modules")
        .map(|entry| entry.expect("a module").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "py"));
    let copy = repo(&[]);
    for path in [folder.join("axle-plugin.toml"), folder.join("main.py")]
        .into_iter()
        .chain(modules)
    {
        let inside = path.strip_prefix(&folder).expect("inside the plugin");
        let target = copy.path().join(inside);
        fs::create_dir_all(target.parent().expect("a folder")).expect("the folder is made");
        fs::write(&target, fs::read(&path).expect("the plugin's file"))
            .expect("the file is copied");
    }
    copy
}

#[test]
fn builds_javascript_and_python_projects_in_one_cached_run() {
    let python = python_plugin();
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        ("print.js", PRINT),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "node ../../print.js web" } }"#,
        ),
        (
            "packages/web/axle.toml",
            "implicitDependencies = [\"api\"]\n",
        ),
        ("packages/docs/package.json", r#"{ "name": "docs" }"#),
        (
            "axle.toml",
            &format!(
                "[plugins.python]\nsource = \"{}\"\ntasks = {{ build = \"node ../../print.js\" }}\n",
                python.path().display().to_string().replace('\\', "/")
            ),
        ),
        (
            "python/pyproject.toml",
            "[tool.uv.workspace]\nmembers = [\"*\"]\n",
        ),
        (
            "python/api/pyproject.toml",
            "[project]\nname = \"api\"\nversion = \"0.1.0\"\ndependencies = [\"core\", \"fastapi\"]\n",
        ),
        (
            "python/core/pyproject.toml",
            "[project]\nname = \"core\"\nversion = \"0.1.0\"\ndependencies = [\"pydantic\"]\n",
        ),
        ("python/uv.lock", PYTHON_LOCK),
    ]);
    let cache = dir.path().join(".axle/cache");
    let cache = cache.to_str().unwrap_or_default();
    let settings = [("AXLE_CACHE", "local:rw"), ("AXLE_CACHE_DIR", cache)];
    let all = |status: &str| {
        ["core#build", "api#build", "web#build"]
            .map(|task| (task.to_owned(), status.to_owned()))
            .to_vec()
    };
    let first = axle!(dir.path(), &["run", "build", "--json"], &settings);
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    assert_eq!(statuses(&first), all("passed"));
    let second = axle!(dir.path(), &["run", "build", "--json"], &settings);
    assert_eq!(statuses(&second), all("cached"));
    write(
        dir.path(),
        &[("python/uv.lock", &PYTHON_LOCK.replace("0.135.1", "0.136.0"))],
    );
    let third = axle!(dir.path(), &["run", "build", "--json"], &settings);
    assert_eq!(
        statuses(&third),
        [
            ("core#build".to_owned(), "cached".to_owned()),
            ("api#build".to_owned(), "passed".to_owned()),
            ("web#build".to_owned(), "passed".to_owned()),
        ]
    );
    let affected = axle!(dir.path(), &["affected", "--json"]);
    assert_eq!(affected.status.code(), Some(0), "{}", stderr(&affected));
    let affected: Value = serde_json::from_str(&stdout(&affected)).expect("JSON");
    let mut reasons: Vec<(String, String)> = affected["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .map(|package| {
            (
                package["name"].as_str().unwrap_or_default().to_owned(),
                package["reason"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    reasons.sort();
    assert_eq!(
        reasons,
        [
            ("api", "lockfile"),
            ("core", "lockfile"),
            ("web", "dependent")
        ]
        .map(|(name, reason)| (name.to_owned(), reason.to_owned()))
    );
}

fn batches(dir: &TempDir) -> Vec<String> {
    fs::read_to_string(dir.path().join(".axle/batches.log"))
        .unwrap_or_default()
        .lines()
        .map(ToOwned::to_owned)
        .collect()
}

fn printed(output: &std::process::Output) -> Vec<(String, String, String)> {
    events(&stdout(output))
        .iter()
        .filter(|event| event["event"] == "output")
        .map(|event| {
            let text = |key: &str| event[key].as_str().unwrap_or_default().to_owned();
            (text("task"), text("stream"), text("line"))
        })
        .collect()
}

#[test]
fn runs_the_tasks_of_a_plugin_in_one_batch_and_caches_each() {
    let dir = git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        ("packages/a/package.json", r#"{ "name": "a" }"#),
        ("packages/b/package.json", r#"{ "name": "b" }"#),
        (
            "axle.toml",
            &format!("[plugins.batches]\nsource = \"{}\"\n", source("batches")),
        ),
    ]);
    let cache = dir.path().join(".axle/cache");
    let cache = cache.to_str().unwrap_or_default();
    let settings = [("AXLE_CACHE", "local:rw"), ("AXLE_CACHE_DIR", cache)];
    let first = axle!(dir.path(), &["run", "check", "--json"], &settings);
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    assert_eq!(batches(&dir), ["a#check b#check"]);
    let line = |task: &str, stream: &str, line: &str| {
        (task.to_owned(), stream.to_owned(), line.to_owned())
    };
    assert_eq!(
        printed(&first),
        [
            line("a#check", "stdout", "check --strict in packages/a"),
            line("b#check", "stdout", "check --strict in packages/b"),
        ]
    );
    let again = axle!(dir.path(), &["run", "check", "--json"], &settings);
    assert_eq!(
        statuses(&again),
        [
            ("a#check".to_owned(), "cached".to_owned()),
            ("b#check".to_owned(), "cached".to_owned()),
        ]
    );
    assert_eq!(printed(&again), printed(&first));
    assert_eq!(batches(&dir).len(), 1);
    write(dir.path(), &[("packages/b/broken", "")]);
    let broken = axle!(dir.path(), &["run", "check", "--json"], &settings);
    assert_eq!(broken.status.code(), Some(1));
    assert_eq!(batches(&dir), ["a#check b#check", "b#check"]);
    assert_eq!(
        statuses(&broken),
        [
            ("a#check".to_owned(), "cached".to_owned()),
            ("b#check".to_owned(), "failed".to_owned()),
        ]
    );
    assert!(printed(&broken).contains(&line("b#check", "stderr", "b is broken")));
}
