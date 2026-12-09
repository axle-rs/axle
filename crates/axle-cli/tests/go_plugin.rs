use axle_test_utils::{
    TempDir, axle, git_repo, installed, official_plugin, statuses, stderr, stdout, write,
};
use serde_json::{Value, json};

const NUMBERS: &str = "package numbers\n\nfunc Answer() int {\n\treturn 42\n}\n";

fn repository() -> TempDir {
    git_repo(&[
        (".gitignore", ".axle/\n"),
        (
            "axle.toml",
            &format!(
                "[plugins.go]\nsource = \"{}\"\ntimeout = 300\n",
                official_plugin("go")
                    .display()
                    .to_string()
                    .replace('\\', "/")
            ),
        ),
        (
            "go/numbers/go.mod",
            "module example.com/numbers\n\ngo 1.22\n",
        ),
        ("go/numbers/numbers.go", NUMBERS),
        (
            "go/numbers/numbers_test.go",
            "package numbers\n\nimport \"testing\"\n\nfunc TestAnswer(t *testing.T) {\n\tif Answer() != 42 {\n\t\tt.Fatal(Answer())\n\t}\n}\n",
        ),
        (
            "go/api/go.mod",
            "module example.com/api\n\ngo 1.22\n\nrequire example.com/numbers v0.0.0\n\nreplace example.com/numbers => ../numbers\n",
        ),
        (
            "go/api/api.go",
            "package api\n\nimport \"example.com/numbers\"\n\nfunc Doubled() int {\n\treturn numbers.Answer() * 2\n}\n",
        ),
    ])
}

#[test]
fn builds_and_tests_go_modules_from_the_cache() {
    if !installed("go") {
        return;
    }
    let dir = repository();
    let cache = dir.path().join(".axle/cache");
    let settings = [
        ("AXLE_CACHE", "local:rw"),
        ("AXLE_CACHE_DIR", cache.to_str().unwrap_or_default()),
    ];
    let listed = axle!(dir.path(), &["list", "--json"], &settings);
    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    let listed: Value = serde_json::from_str(&stdout(&listed)).expect("JSON");
    let api = listed["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .find(|package| package["name"] == "example.com/api")
        .expect("the module is listed");
    assert_eq!(
        (&api["path"], &api["kind"], &api["dependencies"]),
        (
            &json!("go/api"),
            &json!("plugin"),
            &json!(["example.com/numbers"])
        )
    );
    let all = |status: &str| {
        [
            "example.com/numbers#build",
            "example.com/numbers#test",
            "example.com/api#build",
            "example.com/api#test",
        ]
        .map(|task| (task.to_owned(), status.to_owned()))
        .to_vec()
    };
    let run = |dir: &TempDir| {
        let output = axle!(dir.path(), &["run", "build", "test", "--json"], &settings);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let mut found = statuses(&output);
        found.sort_by_key(|(task, _)| all("").iter().position(|(name, _)| name == task));
        found
    };
    assert_eq!(run(&dir), all("passed"));
    assert_eq!(run(&dir), all("cached"));
    write(
        dir.path(),
        &[("go/numbers/numbers.go", &NUMBERS.replace("42", "41 + 1"))],
    );
    assert_eq!(run(&dir), all("passed"));
}
