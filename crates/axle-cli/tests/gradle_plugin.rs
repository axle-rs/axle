use std::fs;

use axle_test_utils::{
    TempDir, axle, copy, git_repo, installed, official_plugin, repo, statuses, stderr, stdout,
};
use serde_json::{Value, json};

fn plugin() -> TempDir {
    let folder = repo(&[]);
    fs::copy(
        official_plugin("gradle").join("axle-plugin.toml"),
        folder.path().join("axle-plugin.toml"),
    )
    .expect("the manifest is copied");
    fs::create_dir_all(folder.path().join("src")).expect("a folder");
    for source in [official_plugin("gradle"), official_plugin("java-shared")] {
        copy(&source.join("src"), &folder.path().join("src"));
    }
    folder
}

#[test]
fn finds_gradle_projects_and_builds_them_from_the_cache() {
    if !installed("java") {
        return;
    }
    let plugin = plugin();
    let dir = git_repo(&[
        (".gitignore", "build/\n.gradle/\n.axle/\n"),
        (
            "axle.toml",
            &format!(
                "[plugins.gradle]\nsource = \"{}\"\ntimeout = 120\n\n[tasks.build]\ntimeout = \"5m\"\n",
                plugin.path().display().to_string().replace('\\', "/")
            ),
        ),
        ("gradle.properties", "org.gradle.daemon=false\n"),
        (
            "settings.gradle.kts",
            "rootProject.name = \"shop\"\ninclude(\":app\", \":lib\")\n",
        ),
        (
            "app/build.gradle.kts",
            "plugins { java }\n\ndependencies { implementation(project(\":lib\")) }\n",
        ),
        ("lib/build.gradle.kts", "plugins { java }\n"),
        (
            "lib/src/main/java/acme/Lib.java",
            "package acme;\n\npublic class Lib {}\n",
        ),
    ]);
    let listed = axle!(dir.path(), &["list", "--json"]);
    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    let listed: Value = serde_json::from_str(&stdout(&listed)).expect("JSON");
    let app = listed["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .find(|package| package["name"] == "app")
        .expect("the project is listed");
    assert_eq!(
        (&app["path"], &app["kind"], &app["dependencies"]),
        (&json!("app"), &json!("plugin"), &json!(["lib"]))
    );
    if !installed("gradle") {
        return;
    }
    let cache = dir.path().join(".axle/cache");
    let settings = [
        ("AXLE_CACHE", "local:rw"),
        ("AXLE_CACHE_DIR", cache.to_str().unwrap_or_default()),
    ];
    let all = |status: &str| {
        ["app#build", "lib#build"]
            .map(|task| (task.to_owned(), status.to_owned()))
            .to_vec()
    };
    for status in ["passed", "cached"] {
        let run = axle!(dir.path(), &["run", "build", "--json"], &settings);
        assert_eq!(run.status.code(), Some(0), "{}", stderr(&run));
        let mut found = statuses(&run);
        found.sort();
        assert_eq!(found, all(status));
    }
}
