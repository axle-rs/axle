use axle_test_utils::{
    TempDir, axle, git_repo, installed, official_plugin, statuses, stderr, stdout, write,
};
use serde_json::{Value, json};

fn manifest(name: &str, dependencies: &str) -> String {
    format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{dependencies}"
    )
}

fn repository() -> TempDir {
    git_repo(&[
        (".gitignore", "target/\n.axle/\n"),
        (
            "axle.toml",
            &format!(
                "[plugins.cargo]\nsource = \"{}\"\ntimeout = 300\ntasks = {{ lint = false }}\n",
                official_plugin("cargo")
                    .display()
                    .to_string()
                    .replace('\\', "/")
            ),
        ),
        (
            "rust/Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
        ),
        ("rust/crates/numbers/Cargo.toml", &manifest("numbers", "")),
        (
            "rust/crates/numbers/src/lib.rs",
            "pub fn answer() -> u32 {\n    42\n}\n\n#[test]\nfn answers() {\n    assert_eq!(answer(), 42);\n}\n",
        ),
        (
            "rust/crates/api/Cargo.toml",
            &manifest("api", "numbers = { path = \"../numbers\" }\n"),
        ),
        (
            "rust/crates/api/src/lib.rs",
            "pub fn doubled() -> u32 {\n    numbers::answer() * 2\n}\n",
        ),
    ])
}

#[test]
fn builds_and_tests_the_crates_of_a_cargo_workspace_from_the_cache() {
    if !installed("cargo") {
        return;
    }
    let dir = repository();
    let target = dir.path().join("rust/target");
    let cache = dir.path().join(".axle/cache");
    let settings = [
        ("AXLE_CACHE", "local:rw"),
        ("AXLE_CACHE_DIR", cache.to_str().unwrap_or_default()),
        ("CARGO_TARGET_DIR", target.to_str().unwrap_or_default()),
    ];
    let listed = axle!(dir.path(), &["list", "--json"], &settings);
    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    let listed: Value = serde_json::from_str(&stdout(&listed)).expect("JSON");
    let api = listed["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .find(|package| package["name"] == "api")
        .expect("the crate is listed");
    assert_eq!(
        (&api["path"], &api["kind"], &api["dependencies"]),
        (
            &json!("rust/crates/api"),
            &json!("plugin"),
            &json!(["numbers"])
        )
    );
    let all = |status: &str| {
        ["numbers#build", "numbers#test", "api#build", "api#test"]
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
        &[(
            "rust/crates/numbers/src/lib.rs",
            "pub fn answer() -> u32 {\n    41 + 1\n}\n",
        )],
    );
    assert_eq!(run(&dir), all("passed"));
}
