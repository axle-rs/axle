use std::fs;

use axle_test_utils::{
    TempDir, axle, copy, git_repo, installed, official_plugin, repo, statuses, stderr, stdout,
};
use serde_json::{Value, json};

fn plugin() -> TempDir {
    let folder = repo(&[]);
    fs::copy(
        official_plugin("maven").join("axle-plugin.toml"),
        folder.path().join("axle-plugin.toml"),
    )
    .expect("the manifest is copied");
    fs::create_dir_all(folder.path().join("src")).expect("a folder");
    for source in [official_plugin("maven"), official_plugin("java-shared")] {
        copy(&source.join("src"), &folder.path().join("src"));
    }
    folder
}

fn pom(body: &str) -> String {
    format!(
        "<project xmlns=\"http://maven.apache.org/POM/4.0.0\">\n  <modelVersion>4.0.0</modelVersion>\n{body}</project>\n"
    )
}

const PARENT: &str = "<parent><groupId>com.acme</groupId><artifactId>shop</artifactId><version>1.0</version></parent>";

#[test]
fn finds_maven_modules_and_builds_them_from_the_cache() {
    if !installed("java") {
        return;
    }
    let plugin = plugin();
    let dir = git_repo(&[
        (".gitignore", "target/\n.axle/\n"),
        (
            "axle.toml",
            &format!(
                "[plugins.maven]\nsource = \"{}\"\ntimeout = 120\n",
                plugin.path().display().to_string().replace('\\', "/")
            ),
        ),
        (
            "pom.xml",
            &pom(
                "<groupId>com.acme</groupId><artifactId>shop</artifactId><version>1.0</version>\n<packaging>pom</packaging><modules><module>app</module><module>lib</module></modules>\n",
            ),
        ),
        (
            "app/pom.xml",
            &pom(&format!(
                "{PARENT}<artifactId>app</artifactId><dependencies><dependency><groupId>com.acme</groupId><artifactId>lib</artifactId><version>1.0</version></dependency></dependencies>\n"
            )),
        ),
        (
            "lib/pom.xml",
            &pom(&format!("{PARENT}<artifactId>lib</artifactId>\n")),
        ),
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
        .expect("the module is listed");
    assert_eq!(
        (&app["path"], &app["kind"], &app["dependencies"]),
        (&json!("app"), &json!("plugin"), &json!(["lib"]))
    );
    if !installed("mvn") {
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
