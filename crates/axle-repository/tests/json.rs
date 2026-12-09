use axle_repository::Error;
use axle_repository::json::{Json, Value, parse, with_entry};

#[test]
fn reads_json_with_comments_and_the_line_of_every_value() {
    let text = "{\n  // tasks\n  \"tasks\": {\n    \"build\": { \"cache\": false },\n    \"lint\": [\"a\", 1]\n  }\n}\n";
    let parsed = parse(text, "settings.json").expect("the file is valid");
    let tasks = parsed.get("tasks").expect("tasks are there");
    assert_eq!(tasks.line, 3);
    let build = tasks.get("build").expect("build is there");
    assert_eq!(build.line, 4);
    assert_eq!(build.get("cache").and_then(Json::as_bool), Some(false));
    let lint = tasks.get("lint").expect("lint is there");
    assert_eq!(lint.line, 5);
    assert_eq!(lint.strings(), None);
    assert_eq!(lint.items()[1].value, Value::Number("1".to_owned()));
    assert_eq!(
        tasks
            .entries()
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["build", "lint"]
    );
}

#[test]
fn names_the_line_and_column_of_a_mistake() {
    let Err(Error::Parse {
        file, line, column, ..
    }) = parse("{\n  \"a\": 1,\n  \"b\" 2\n}", "settings.json")
    else {
        panic!("a missing colon is a mistake");
    };
    assert_eq!((file.as_str(), line, column), ("settings.json", 3, 7));
}

#[test]
fn adds_an_entry_in_order_and_keeps_the_rest_of_the_file() {
    let text = "{\n\t\"name\": \"root\",\n\t// tools\n\t\"devDependencies\": {\n\t\t\"@acme/lint\": \"^1.0.0\",\n\t\t\"typescript\": \"^6.0.0\"\n\t}\n}\n";
    let changed = with_entry(
        text,
        "package.json",
        "devDependencies",
        "@axle-rs/axle",
        "^1.0.0",
    )
    .expect("the file is valid");
    assert_eq!(
        changed,
        "{\n\t\"name\": \"root\",\n\t// tools\n\t\"devDependencies\": {\n\t\t\"@acme/lint\": \"^1.0.0\",\n\t\t\"@axle-rs/axle\": \"^1.0.0\",\n\t\t\"typescript\": \"^6.0.0\"\n\t}\n}\n"
    );
}

#[test]
fn adds_the_object_when_it_is_missing() {
    let changed = with_entry(
        "{\n  \"name\": \"root\"\n}\n",
        "package.json",
        "devDependencies",
        "@axle-rs/axle",
        "^1.0.0",
    )
    .expect("the file is valid");
    let parsed = parse(&changed, "package.json").expect("the result is valid");
    assert_eq!(
        parsed
            .get("devDependencies")
            .and_then(|found| found.get("@axle-rs/axle"))
            .and_then(|found| found.as_str()),
        Some("^1.0.0")
    );
    assert!(
        changed.starts_with("{\n  \"name\": \"root\",\n"),
        "{changed}"
    );
}

#[test]
fn refuses_a_file_that_holds_no_object() {
    let Err(Error::Parse { reason, .. }) =
        with_entry("[]", "package.json", "devDependencies", "a", "1")
    else {
        panic!("a list isn't a package.json");
    };
    assert!(reason.contains("must hold an object"), "{reason}");
}
