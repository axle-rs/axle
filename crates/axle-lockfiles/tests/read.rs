use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use axle_lockfiles::{Error, Importer, Lockfile, read};
use serde_json::Value;

const PATHS: [&str; 4] = [".", "packages/a", "packages/b", "packages/c"];

fn fixture(manager: &str, stage: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/lockfiles")
        .join(manager)
        .join(stage)
}

fn ranges(manifest: &Value) -> Vec<(String, String)> {
    ["dependencies", "devDependencies", "optionalDependencies"]
        .iter()
        .filter_map(|field| manifest[field].as_object())
        .flatten()
        .map(|(name, range)| (name.clone(), range.as_str().unwrap_or_default().to_owned()))
        .collect()
}

type Ranges = Vec<(String, String)>;

fn manifests(folder: &Path) -> Vec<Ranges> {
    PATHS
        .iter()
        .map(|path| {
            let text = fs::read_to_string(folder.join(path).join("package.json"))
                .expect("package.json is readable");
            let manifest: Value = serde_json::from_str(&text).expect("package.json parses");
            ranges(&manifest)
        })
        .collect()
}

fn read_with(file: &str, text: &str, manifests: &[Ranges]) -> Result<Lockfile, Error> {
    let importers: Vec<Importer<'_>> = PATHS
        .iter()
        .zip(manifests)
        .map(|(path, ranges)| Importer { path, ranges })
        .collect();
    read(file, text, &importers)
}

fn text(manager: &str, stage: &str, file: &str) -> String {
    fs::read_to_string(fixture(manager, stage).join(file)).expect("the lockfile is readable")
}

fn read_fixture(manager: &str, file: &str, stage: &str) -> Lockfile {
    let manifests = manifests(&fixture(manager, stage));
    read_with(file, &text(manager, stage, file), &manifests).expect("the lockfile is read")
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|&item| item.to_owned()).collect()
}

fn normalised(lockfile: &Lockfile) -> Vec<BTreeSet<String>> {
    lockfile
        .uses
        .iter()
        .map(|uses| uses.iter().map(|item| item.replace("@npm:", "@")).collect())
        .collect()
}

fn changed(before: &Lockfile, after: &Lockfile) -> Vec<&'static str> {
    PATHS
        .iter()
        .zip(before.uses.iter().zip(&after.uses))
        .filter(|(_, (before, after))| before != after)
        .map(|(path, _)| *path)
        .collect()
}

fn expected_before() -> Vec<BTreeSet<String>> {
    vec![
        set(&["is-number@7.0.0"]),
        set(&["is-number@6.0.0", "is-odd@3.0.0"]),
        set(&[
            "is-buffer@1.1.6",
            "is-even@1.0.0",
            "is-number@3.0.0",
            "is-odd@0.1.2",
            "kind-of@3.2.2",
        ]),
        BTreeSet::new(),
    ]
}

fn reads_a_fixture(manager: &str, file: &str) {
    let before = read_fixture(manager, file, "before");
    let after = read_fixture(manager, file, "after");
    assert_eq!(normalised(&before), expected_before(), "{manager}");
    assert_eq!(changed(&before, &after), ["packages/a"], "{manager}");
}

#[test]
fn reads_what_each_package_uses_from_a_pnpm_lockfile() {
    reads_a_fixture("pnpm", "pnpm-lock.yaml");
}

#[test]
fn reads_aube_and_nub_lockfiles_like_a_pnpm_lockfile() {
    let manifests = manifests(&fixture("pnpm", "before"));
    for file in ["aube-lock.yaml", "nub.lock"] {
        let lockfile = read_with(file, &text("pnpm", "before", "pnpm-lock.yaml"), &manifests)
            .expect("the lockfile is read");
        assert_eq!(normalised(&lockfile), expected_before(), "{file}");
    }
}

#[test]
fn reads_what_each_package_uses_from_an_npm_lockfile() {
    reads_a_fixture("npm", "package-lock.json");
}

#[test]
fn reads_what_each_package_uses_from_a_yarn_1_lockfile() {
    reads_a_fixture("yarn1", "yarn.lock");
}

#[test]
fn reads_what_each_package_uses_from_a_modern_yarn_lockfile() {
    reads_a_fixture("yarn4", "yarn.lock");
}

#[test]
fn reads_what_each_package_uses_from_a_bun_lockfile() {
    reads_a_fixture("bun", "bun.lock");
}

#[test]
fn notices_a_change_deep_in_the_tree() {
    let manifests = manifests(&fixture("yarn1", "before"));
    let text = text("yarn1", "before", "yarn.lock");
    let deeper = text.replace("version \"1.1.6\"", "version \"1.1.7\"");
    let before = read_with("yarn.lock", &text, &manifests).expect("read");
    let after = read_with("yarn.lock", &deeper, &manifests).expect("read");
    assert_eq!(changed(&before, &after), ["packages/b"]);
}

#[test]
fn reads_scoped_and_quoted_yarn_1_entries() {
    let text = "# yarn lockfile v1\n\n\"@scope/x@^1.0.0\", \"@scope/x@^1.1.0\":\n  version \"1.2.0\"\n  dependencies:\n    \"@scope/y\" \"2.0.0\"\n\n\"@scope/y@2.0.0\":\n  version \"2.0.0\"\n";
    let ranges = [("@scope/x".to_owned(), "^1.1.0".to_owned())];
    let importers = [Importer {
        path: ".",
        ranges: &ranges,
    }];
    let lockfile = read("yarn.lock", text, &importers).expect("the lockfile is read");
    assert_eq!(lockfile.uses[0], set(&["@scope/x@1.2.0", "@scope/y@2.0.0"]));
}

#[test]
fn refuses_formats_it_cannot_read() {
    let manifests = manifests(&fixture("npm", "before"));
    assert_eq!(
        read_with("bun.lockb", "\0binary", &manifests),
        Err(Error::Binary)
    );
    assert_eq!(
        read_with("deno.lock", "{}", &manifests),
        Err(Error::Unknown("deno.lock".to_owned()))
    );
    assert_eq!(
        read_with("pnpm-lock.yaml", "lockfileVersion: '5.4'\n", &manifests),
        Err(Error::Version("5.4".to_owned()))
    );
    assert_eq!(
        read_with(
            "package-lock.json",
            r#"{ "lockfileVersion": 1 }"#,
            &manifests
        ),
        Err(Error::Version("1".to_owned()))
    );
    assert_eq!(
        read_with("bun.lock", r#"{ "lockfileVersion": 3 }"#, &manifests),
        Err(Error::Version("3".to_owned()))
    );
    assert!(matches!(
        read_with("package-lock.json", "{", &manifests),
        Err(Error::Parse(_))
    ));
}

#[test]
fn keeps_commas_inside_strings_in_a_bun_lockfile() {
    let manifests = manifests(&fixture("bun", "before"));
    let text = text("bun", "before", "bun.lock").replacen("\"sha512-", "\"sha512-a,}", 1);
    assert!(read_with("bun.lock", &text, &manifests).is_ok());
}

#[test]
fn follows_the_commit_of_a_dependency_fetched_from_git() {
    let ranges = [("tool".to_owned(), "github:acme/tool".to_owned())];
    let importers = [Importer {
        path: ".",
        ranges: &ranges,
    }];
    for (file, text, expected) in [
        (
            "package-lock.json",
            r#"{ "lockfileVersion": 3, "packages": { "": { "dependencies": { "tool": "github:acme/tool" } }, "node_modules/tool": { "version": "1.0.0", "resolved": "git+ssh://git@github.com/acme/tool.git#COMMIT" } } }"#,
            "tool@git+ssh://git@github.com/acme/tool.git#1a2b3c",
        ),
        (
            "yarn.lock",
            "# yarn lockfile v1\n\n\"tool@github:acme/tool\":\n  version \"1.0.0\"\n  resolved \"https://codeload.github.com/acme/tool/tar.gz/COMMIT\"\n",
            "tool@https://codeload.github.com/acme/tool/tar.gz/1a2b3c",
        ),
    ] {
        let uses = |commit: &str| {
            read(file, &text.replace("COMMIT", commit), &importers)
                .expect("the lockfile is read")
                .uses
        };
        assert_eq!(uses("1a2b3c"), [set(&[expected])], "{file}");
        assert_ne!(uses("1a2b3c"), uses("4d5e6f"), "{file}");
    }
}
