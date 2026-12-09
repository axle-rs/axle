use std::fs;
use std::time::{Duration, Instant};

use axle_plugin::{
    DEFAULT_TIMEOUT, Dependency, Described, Error, Known, Plugin, Repository, Resolved, Severity,
    Violation, Written, ask, check, sync,
};
use axle_test_utils::{TempDir, plugin as fixture, plugin_starts, repo, write};
use serde_json::{Map, Value, json};

const API: &str = r#"{ "name": "api", "dependsOn": ["web"], "lockfile": [{ "name": "fastapi", "version": "0.135.1" }], "tasks": { "build": "uv build" } }"#;

fn plugin(name: &str) -> Plugin {
    Plugin {
        name: name.to_owned(),
        folder: fixture(name),
        settings: Map::new(),
        timeout: DEFAULT_TIMEOUT,
    }
}

fn repository() -> TempDir {
    repo(&[
        ("services/api/service.json", API),
        ("services/docs/readme.md", "not a service"),
    ])
}

fn known() -> Vec<Known> {
    vec![Known {
        name: "web".to_owned(),
        folder: "packages/web".to_owned(),
    }]
}

fn failure(plugin: &Plugin) -> Error {
    let root = repository();
    ask(
        plugin,
        &Repository::new(root.path().to_path_buf()),
        &known(),
    )
    .expect_err("the plugin fails")
}

#[test]
fn finds_projects_and_adds_their_tasks() {
    let root = repository();
    let answers = ask(
        &plugin("services"),
        &Repository::new(root.path().to_path_buf()),
        &known(),
    )
    .expect("the plugin answers");
    let [api] = answers.projects.as_slice() else {
        panic!("one project, got {:?}", answers.projects);
    };
    assert_eq!(
        (
            api.name.as_str(),
            api.folder.as_str(),
            api.dependencies.as_slice()
        ),
        ("api", "services/api", ["web".to_owned()].as_slice())
    );
    assert_eq!(
        api.lockfile,
        [Resolved {
            name: "fastapi".to_owned(),
            version: "0.135.1".to_owned()
        }]
    );
    let [build] = answers.tasks.as_slice() else {
        panic!("one task, got {:?}", answers.tasks);
    };
    assert_eq!(
        (
            build.project.as_str(),
            build.name.as_str(),
            build.command.as_str()
        ),
        ("api", "build", "uv build")
    );
    assert_eq!(build.settings.get("outputs"), Some(&json!(["out/**"])));
}

#[test]
fn asks_again_only_when_what_it_reads_changes() {
    let root = repository();
    let services = plugin("services");
    let first = ask(
        &services,
        &Repository::new(root.path().to_path_buf()),
        &known(),
    )
    .expect("answers");
    assert_eq!(
        ask(
            &services,
            &Repository::new(root.path().to_path_buf()),
            &known()
        )
        .expect("answers"),
        first
    );
    assert_eq!(plugin_starts(root.path()), 1);
    write(
        root.path(),
        &[(
            "services/api/service.json",
            &API.replace("uv build", "uv build --wheel"),
        )],
    );
    let changed = ask(
        &services,
        &Repository::new(root.path().to_path_buf()),
        &known(),
    )
    .expect("answers");
    assert_eq!(changed.tasks[0].command, "uv build --wheel");
    assert_eq!(plugin_starts(root.path()), 2);
    let mut configured = services;
    configured
        .settings
        .insert("python".to_owned(), Value::String("3.14".to_owned()));
    ask(
        &configured,
        &Repository::new(root.path().to_path_buf()),
        &known(),
    )
    .expect("answers");
    assert_eq!(plugin_starts(root.path()), 3);
    ask(
        &configured,
        &Repository::new(root.path().to_path_buf()),
        &[],
    )
    .expect("answers");
    assert_eq!(plugin_starts(root.path()), 4);
}

#[test]
fn asks_again_when_the_plugin_changes_even_in_files_it_ignores() {
    let root = repository();
    let read = |name: &str| fs::read_to_string(fixture(name)).expect("the fixture is read");
    let copy = repo(&[
        (
            "services/axle-plugin.toml",
            &read("services/axle-plugin.toml"),
        ),
        ("services/index.mjs", &read("services/index.mjs")),
        ("services/.gitignore", "dist/\n"),
        ("services/dist/plugin.mjs", "export {}\n"),
        ("serve.mjs", &read("serve.mjs")),
    ]);
    let services = Plugin {
        folder: copy.path().join("services"),
        ..plugin("services")
    };
    ask(
        &services,
        &Repository::new(root.path().to_path_buf()),
        &known(),
    )
    .expect("answers");
    write(
        copy.path(),
        &[("services/dist/plugin.mjs", "export const built = 2\n")],
    );
    ask(
        &services,
        &Repository::new(root.path().to_path_buf()),
        &known(),
    )
    .expect("answers");
    assert_eq!(plugin_starts(root.path()), 2);
    write(
        copy.path(),
        &[
            ("services/.venv/lib/site.py", "x = 1\n"),
            ("services/__pycache__/plugin.pyc", "cached\n"),
        ],
    );
    ask(
        &services,
        &Repository::new(root.path().to_path_buf()),
        &known(),
    )
    .expect("answers");
    assert_eq!(plugin_starts(root.path()), 2);
}

#[test]
fn says_what_a_plugin_that_stops_printed() {
    let error = failure(&plugin("crashes"));
    assert_eq!(error.code(), "plugin-stopped");
    assert_eq!(
        error.to_string(),
        "the plugin crashes stopped while starting"
    );
    assert!(
        error.hint().contains("Traceback: something broke"),
        "{}",
        error.hint()
    );
}

#[test]
fn stops_a_plugin_that_never_answers() {
    let started = Instant::now();
    let error = failure(&Plugin {
        timeout: Duration::from_secs(1),
        ..plugin("hangs")
    });
    assert_eq!(error.code(), "plugin-timed-out");
    assert!(started.elapsed() < Duration::from_secs(15));
}

#[test]
fn refuses_answers_that_arent_the_protocol() {
    let error = failure(&plugin("nonsense"));
    assert_eq!(error.code(), "plugin-answer-has-a-mistake");
    assert!(
        error.to_string().contains("hello from the plugin"),
        "{error}"
    );
    let future = failure(&plugin("future"));
    assert_eq!(future.code(), "plugin-protocol-unsupported");
}

#[test]
fn passes_on_the_reason_a_plugin_gives() {
    let error = failure(&plugin("refuses"));
    assert_eq!(error.code(), "plugin-failed");
    assert_eq!(
        error.to_string(),
        "the plugin refuses failed while finding projects: pyproject.toml has no [tool.uv.workspace]"
    );
}

#[test]
fn fails_at_once_when_a_plugin_cannot_read_a_request() {
    let started = Instant::now();
    let error = failure(&plugin("confused"));
    assert_eq!(error.code(), "plugin-failed");
    assert!(
        error.to_string().ends_with("the line is not JSON"),
        "{error}"
    );
    assert!(started.elapsed() < DEFAULT_TIMEOUT / 2);
}

#[test]
fn needs_a_manifest_with_a_command() {
    let folder = repo(&[(
        "axle-plugin.toml",
        "name = \"empty\"\nprotocol = 1\ncommand = []\n",
    )]);
    let empty = Plugin {
        folder: folder.path().to_path_buf(),
        ..plugin("empty")
    };
    assert_eq!(failure(&empty).code(), "plugin-manifest-has-a-mistake");
    let missing = Plugin {
        folder: folder.path().join("missing"),
        ..plugin("missing")
    };
    assert_eq!(failure(&missing).code(), "plugin-not-found");
}

#[test]
fn keeps_projects_inside_the_repository() {
    let serve = fixture("serve.mjs")
        .display()
        .to_string()
        .replace('\\', "/");
    let folder = repo(&[
        (
            "axle-plugin.toml",
            "name = \"outside\"\nprotocol = 1\ncommand = [\"node\", \"index.mjs\"]\n",
        ),
        (
            "index.mjs",
            &format!(
                "import {{ serve }} from 'file://{}{serve}'\nserve({{ initialize: () => ({{ protocol: 1, capabilities: ['discover'] }}), discover: () => ({{ projects: [{{ name: 'x', folder: '../x' }}] }}) }})\n",
                if serve.starts_with('/') { "" } else { "/" }
            ),
        ),
    ]);
    let outside = Plugin {
        folder: folder.path().to_path_buf(),
        ..plugin("outside")
    };
    let error = failure(&outside);
    assert_eq!(error.code(), "plugin-answer-has-a-mistake");
    assert!(error.to_string().contains("../x"), "{error}");
}

#[test]
fn finds_dependencies_between_projects_it_knows() {
    let root = repo(&[(
        "services/api/service.json",
        r#"{ "name": "api", "usedBy": ["web"] }"#,
    )]);
    let answers = ask(
        &plugin("services"),
        &Repository::new(root.path().to_path_buf()),
        &known(),
    )
    .expect("the plugin answers");
    assert_eq!(
        answers.dependencies,
        [Dependency {
            from: "web".to_owned(),
            to: "api".to_owned()
        }]
    );
    assert_eq!(answers.capabilities, ["discover", "tasks", "dependencies"]);
    let unknown = repo(&[(
        "services/api/service.json",
        r#"{ "name": "api", "usedBy": ["mobile"] }"#,
    )]);
    let error = ask(
        &plugin("services"),
        &Repository::new(unknown.path().to_path_buf()),
        &known(),
    )
    .expect_err("mobile is unknown");
    assert_eq!(error.code(), "plugin-answer-has-a-mistake");
    assert!(
        error.to_string().contains("Axle doesn't know mobile"),
        "{error}"
    );
}

fn described() -> Vec<Described> {
    vec![Described {
        name: "web".to_owned(),
        folder: "packages/web".to_owned(),
        kind: "package".to_owned(),
        tags: vec!["type:app".to_owned()],
        dependencies: Vec::new(),
    }]
}

#[test]
fn asks_for_the_files_to_sync_and_the_rules_broken() {
    let root = repo(&[]);
    let tidy = plugin("tidy");
    assert_eq!(
        sync(&tidy, root.path(), &described()).expect("the plugin syncs"),
        [Written {
            path: "PROJECTS.md".to_owned(),
            contents: "web packages/web package type:app\n".to_owned(),
        }]
    );
    assert_eq!(
        check(&tidy, root.path(), &described()).expect("the plugin checks"),
        [Violation {
            rule: "readme".to_owned(),
            message: "has no README.md".to_owned(),
            project: Some("web".to_owned()),
            file: Some("packages/web/README.md".to_owned()),
            line: None,
            severity: Severity::Error,
            hint: None,
        }]
    );
    let services = plugin("services");
    assert_eq!(sync(&services, root.path(), &described()), Ok(Vec::new()));
    assert_eq!(check(&services, root.path(), &described()), Ok(Vec::new()));
}
