use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("the fixture file is readable")
}

fn keys(manifest: &Value, field: &str) -> Vec<String> {
    manifest[field]
        .as_object()
        .map_or_else(Vec::new, |object| object.keys().cloned().collect())
}

#[test]
fn every_expected_json_matches_the_files_of_its_fixture() {
    let mut checked = 0;
    for entry in fs::read_dir(fixtures()).expect("the fixtures folder exists") {
        let folder = entry.expect("the fixture entry is readable").path();
        if !folder.is_dir()
            || ["ci", "lockfiles", "plugins", "templates"]
                .iter()
                .any(|name| folder.ends_with(name))
        {
            continue;
        }
        let expected: Value = serde_json::from_str(&read(&folder.join("expected.json")))
            .expect("expected.json parses");
        if let Some(error) = expected.get("error") {
            let file = error["file"].as_str().expect("the error names a file");
            assert!(
                serde_json::from_str::<Value>(&read(&folder.join(file))).is_err(),
                "{} should be broken",
                folder.display()
            );
        } else {
            let packages = expected["packages"]
                .as_array()
                .expect("expected.json lists packages");
            let names: Vec<&str> = packages
                .iter()
                .map(|entry| entry["name"].as_str().expect("each package has a name"))
                .collect();
            for entry in packages {
                let path = entry["path"].as_str().expect("each package has a path");
                let manifest: Value =
                    serde_json::from_str(&read(&folder.join(path).join("package.json")))
                        .expect("package.json parses");
                assert_eq!(manifest["name"], entry["name"], "{path}");
                assert_eq!(
                    Value::from(keys(&manifest, "scripts")),
                    entry["scripts"],
                    "{path}"
                );
                let dependencies: Vec<String> = keys(&manifest, "dependencies")
                    .into_iter()
                    .filter(|name| names.contains(&name.as_str()))
                    .collect();
                assert_eq!(Value::from(dependencies), entry["dependencies"], "{path}");
            }
        }
        checked += 1;
    }
    assert!(checked > 0);
}
