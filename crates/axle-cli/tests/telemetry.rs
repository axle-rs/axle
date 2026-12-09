use std::path::Path;

use axle_test_utils::{FakeCollector, TempDir, axle, events, git_repo, named, stderr, stdout};
use serde_json::Value;

fn shop() -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "shop", "private": true, "workspaces": ["packages/*"], "packageManager": "npm@11.0.0" }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        (
            "packages/ui/package.json",
            r#"{ "name": "ui", "scripts": { "build": "node -e \"\"" } }"#,
        ),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "dependencies": { "ui": "*" }, "scripts": { "build": "node -e \"process.exit(Number(process.env.FAIL ?? 0))\"" } }"#,
        ),
    ])
}

fn spans(collector: &FakeCollector, request: usize) -> Vec<Value> {
    collector.received()[request].body["resourceSpans"][0]["scopeSpans"][0]["spans"]
        .as_array()
        .expect("a list of spans")
        .clone()
}

fn attribute<'a>(span: &'a Value, key: &str) -> &'a Value {
    let found = span["attributes"]
        .as_array()
        .and_then(|attributes| attributes.iter().find(|attribute| attribute["key"] == key))
        .unwrap_or_else(|| panic!("{span} has no {key}"));
    found["value"]
        .as_object()
        .and_then(|value| value.values().next())
        .expect("a value")
}

#[test]
fn sends_a_trace_of_each_run_to_the_collector() {
    let collector = FakeCollector::start();
    let dir = shop();
    let cache = dir.path().join(".axle/cache");
    let variables = [
        ("OTEL_EXPORTER_OTLP_ENDPOINT", collector.endpoint.as_str()),
        ("OTEL_EXPORTER_OTLP_HEADERS", "x-api-key=secret%20key"),
        ("OTEL_SERVICE_NAME", "shop-ci"),
        ("AXLE_CACHE", "local:rw"),
        ("AXLE_CACHE_DIR", cache.to_str().expect("a UTF-8 path")),
    ];
    let first = axle!(dir.path(), &["run", "build"], &variables);
    assert!(first.status.success(), "{}", stderr(&first));
    let received = collector.received();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].path, "/v1/traces");
    assert!(
        received[0]
            .headers
            .iter()
            .any(|(name, value)| name == "x-api-key" && value == "secret key"),
        "{:?}",
        received[0].headers
    );
    assert_eq!(
        received[0].body["resourceSpans"][0]["resource"]["attributes"][0]["value"]["stringValue"],
        "shop-ci"
    );
    let found = spans(&collector, 0);
    let names: Vec<&str> = found
        .iter()
        .map(|span| span["name"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(names, ["axle run build", "ui#build", "web#build"]);
    let (run, tasks) = found.split_first().expect("a span for the run");
    for task in tasks {
        assert_eq!(task["traceId"], run["traceId"]);
        assert_eq!(task["parentSpanId"], run["spanId"]);
        assert_eq!(attribute(task, "axle.status"), "passed");
        assert!(attribute(task, "axle.hash").is_string());
    }
    assert_eq!(attribute(run, "axle.tasks"), "2");
    let second = axle!(dir.path(), &["run", "build"], &variables);
    assert!(second.status.success(), "{}", stderr(&second));
    assert!(stdout(&second).contains("cached"), "{}", stdout(&second));
    let cached = spans(&collector, 1);
    assert_eq!(attribute(&cached[1], "axle.cache.hit"), true);
    assert!(attribute(&cached[1], "axle.cache.saved_ms").is_string());
    assert_ne!(cached[0]["traceId"], run["traceId"]);
    let failed = axle!(
        dir.path(),
        &["run", "build", "--force", "--env-mode", "loose"],
        &[variables[0], variables[3], variables[4], ("FAIL", "1")]
    );
    assert!(!failed.status.success());
    let broken = spans(&collector, 2);
    assert_eq!(broken[0]["status"]["code"], 2);
    assert_eq!(broken[2]["status"]["code"], 2);
    assert!(broken[1].get("status").is_none());
}

#[test]
fn sends_nothing_unless_asked_and_warns_when_it_cannot() {
    let dir = shop();
    let quiet = axle!(dir.path(), &["run", "build", "--json"]);
    assert!(quiet.status.success(), "{}", stderr(&quiet));
    assert_eq!(
        named(&events(&stdout(&quiet)), "warning"),
        [] as [&Value; 0]
    );
    for (variables, code) in [
        (
            vec![
                ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://127.0.0.1:4317"),
                ("OTEL_EXPORTER_OTLP_PROTOCOL", "grpc"),
            ],
            "telemetry-protocol-unsupported",
        ),
        (
            vec![("OTEL_EXPORTER_OTLP_ENDPOINT", "http://127.0.0.1:9")],
            "telemetry-not-sent",
        ),
    ] {
        let output = axle!(dir.path(), &["run", "build", "--json"], &variables);
        assert!(output.status.success(), "{}", stderr(&output));
        let printed = events(&stdout(&output));
        let warnings = named(&printed, "warning");
        assert_eq!(warnings.len(), 1, "{printed:?}");
        assert_eq!(warnings[0]["code"], code);
    }
    let disabled = axle!(
        Path::new(dir.path()),
        &["run", "build", "--json"],
        &[
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://127.0.0.1:9"),
            ("OTEL_SDK_DISABLED", "true"),
        ]
    );
    assert_eq!(
        named(&events(&stdout(&disabled)), "warning"),
        [] as [&Value; 0]
    );
}
