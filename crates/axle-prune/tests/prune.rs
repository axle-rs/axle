use std::fs;
use std::path::{Path, PathBuf};

use axle_lockfiles::{Error, Importer, read};
use axle_prune::{Manifest, production_lockfile, production_manifest, trimmed};
use serde_json::Value;

const KEPT: [&str; 3] = [".", "packages/a", "packages/c"];
const MANAGERS: [(&str, &str); 5] = [
    ("pnpm", "pnpm-lock.yaml"),
    ("npm", "package-lock.json"),
    ("yarn1", "yarn.lock"),
    ("yarn4", "yarn.lock"),
    ("bun", "bun.lock"),
];

fn fixture(manager: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/lockfiles")
        .join(manager)
        .join("before")
}

fn ranges(folder: &Path, path: &str) -> Vec<(String, String)> {
    let text = fs::read_to_string(folder.join(path).join("package.json")).expect("package.json");
    let manifest: Value = serde_json::from_str(&text).expect("package.json parses");
    ["dependencies", "devDependencies", "optionalDependencies"]
        .iter()
        .filter_map(|field| manifest[field].as_object())
        .flatten()
        .map(|(name, range)| (name.clone(), range.as_str().unwrap_or_default().to_owned()))
        .collect()
}

#[test]
fn keeps_what_the_kept_packages_use_and_drops_the_rest() {
    for (manager, file) in MANAGERS {
        let folder = fixture(manager);
        let text = fs::read_to_string(folder.join(file)).expect("the lockfile");
        let all: Vec<Vec<(String, String)>> =
            KEPT.iter().map(|path| ranges(&folder, path)).collect();
        let importers: Vec<Importer<'_>> = KEPT
            .iter()
            .zip(&all)
            .map(|(path, ranges)| Importer { path, ranges })
            .collect();
        let pruned = trimmed(file, &text, &importers).expect("the lockfile is trimmed");
        assert_eq!(
            read(file, &pruned, &importers),
            read(file, &text, &importers),
            "{manager}"
        );
        assert!(pruned.len() < text.len(), "{manager}");
        for gone in ["is-even", "packages/b\"", "packages/b:"] {
            assert!(!pruned.contains(gone), "{manager}: {gone}\n{pruned}");
        }
        assert!(pruned.contains("is-odd"), "{manager}");
        let original: Vec<&str> = text
            .lines()
            .map(|line| line.trim_end_matches(','))
            .collect();
        for line in pruned.lines() {
            assert!(
                original.contains(&line.trim_end_matches(',')),
                "{manager}: {line}"
            );
        }
    }
}

#[test]
fn trims_aube_and_nub_lockfiles_like_a_pnpm_lockfile() {
    let folder = fixture("pnpm");
    let text = fs::read_to_string(folder.join("pnpm-lock.yaml")).expect("the lockfile");
    let all: Vec<Vec<(String, String)>> = KEPT.iter().map(|path| ranges(&folder, path)).collect();
    let importers: Vec<Importer<'_>> = KEPT
        .iter()
        .zip(&all)
        .map(|(path, ranges)| Importer { path, ranges })
        .collect();
    for file in ["aube-lock.yaml", "nub.lock"] {
        assert_eq!(
            trimmed(file, &text, &importers),
            trimmed("pnpm-lock.yaml", &text, &importers),
            "{file}"
        );
        assert_eq!(
            production_lockfile(file, &text, &importers),
            production_lockfile("pnpm-lock.yaml", &text, &importers),
            "{file}"
        );
    }
}

#[test]
fn refuses_a_lockfile_it_cant_read() {
    assert_eq!(trimmed("bun.lockb", "", &[]), Err(Error::Binary));
    assert!(matches!(
        trimmed("package-lock.json", "{", &[]),
        Err(Error::Parse(_))
    ));
}

fn root(ranges: &[(String, String)]) -> [Importer<'_>; 1] {
    [Importer { path: ".", ranges }]
}

fn range(name: &str, range: &str) -> Vec<(String, String)> {
    vec![(name.to_owned(), range.to_owned())]
}

#[test]
fn keeps_a_yarn_classic_entry_named_through_an_alias() {
    let text = "# yarn lockfile v1\n\n\n\"string-width-cjs@npm:string-width@^4.2.0\", string-width@^4.1.0:\n  version \"4.2.3\"\n  resolved \"https://registry.yarnpkg.com/string-width/-/string-width-4.2.3.tgz\"\n\nis-even@^1.0.0:\n  version \"1.0.0\"\n";
    let ranges = range("string-width", "^4.1.0");
    let pruned = trimmed("yarn.lock", text, &root(&ranges)).expect("trimmed");
    assert!(pruned.contains("string-width-4.2.3.tgz"), "{pruned}");
    assert!(!pruned.contains("is-even"), "{pruned}");
}

#[test]
fn keeps_the_patches_yarn_adds_to_what_is_kept() {
    let text = "__metadata:\n  version: 8\n  cacheKey: 10c0\n\n\"root@workspace:.\":\n  version: 0.0.0-use.local\n  resolution: \"root@workspace:.\"\n  dependencies:\n    typescript: \"npm:^5\"\n  languageName: unknown\n  linkType: soft\n\n\"typescript@npm:^5\":\n  version: 5.4.5\n  resolution: \"typescript@npm:5.4.5\"\n  languageName: node\n  linkType: hard\n\n\"typescript@patch:typescript@npm%3A^5#optional!builtin<compat/typescript>\":\n  version: 5.4.5\n  resolution: \"typescript@patch:typescript@npm%3A5.4.5#optional!builtin<compat/typescript>::version=5.4.5&hash=5adc0c\"\n  languageName: node\n  linkType: hard\n\n\"is-even@npm:^1\":\n  version: 1.0.0\n  resolution: \"is-even@npm:1.0.0\"\n  languageName: node\n  linkType: hard\n";
    let ranges = range("typescript", "^5");
    let pruned = trimmed("yarn.lock", text, &root(&ranges)).expect("trimmed");
    assert!(pruned.contains("hash=5adc0c"), "{pruned}");
    assert!(!pruned.contains("is-even"), "{pruned}");
}

#[test]
fn drops_what_is_nested_under_a_package_that_goes() {
    let npm = r#"{
  "name": "root",
  "lockfileVersion": 3,
  "packages": {
    "": { "name": "root", "workspaces": ["packages/*"] },
    "node_modules/a": { "resolved": "packages/a", "link": true },
    "node_modules/b": { "resolved": "packages/b", "link": true },
    "node_modules/is-odd": { "version": "3.0.1" },
    "node_modules/x": { "version": "1.0.0", "dependencies": { "is-odd": "^0.1.0" } },
    "node_modules/x/node_modules/is-odd": { "version": "3.0.1" },
    "packages/a": { "name": "a", "dependencies": { "is-odd": "^3.0.1" } },
    "packages/b": { "name": "b", "dependencies": { "x": "^1.0.0" } },
    "packages/b/node_modules/is-odd": { "version": "3.0.1" }
  }
}
"#;
    let none = Vec::new();
    let a = range("is-odd", "^3.0.1");
    let importers = [
        Importer {
            path: ".",
            ranges: &none,
        },
        Importer {
            path: "packages/a",
            ranges: &a,
        },
    ];
    let pruned = trimmed("package-lock.json", npm, &importers).expect("trimmed");
    for gone in ["node_modules/x", "packages/b", "node_modules/b\""] {
        assert!(!pruned.contains(gone), "{gone}\n{pruned}");
    }
    assert!(pruned.contains("\"node_modules/is-odd\""), "{pruned}");

    let bun = r#"{
  "lockfileVersion": 1,
  "workspaces": {
    "": { "name": "root" },
    "packages/a": { "name": "a", "dependencies": { "is-odd": "^3.0.1" } },
    "packages/b": { "name": "b", "dependencies": { "is-odd": "^0.1.0" } },
  },
  "packages": {
    "a": ["a@workspace:packages/a"],
    "b": ["b@workspace:packages/b"],
    "b/is-odd": ["is-odd@3.0.1", "", {}, "sha512-b"],
    "is-odd": ["is-odd@3.0.1", "", {}, "sha512-a"],
  }
}
"#;
    let pruned = trimmed("bun.lock", bun, &importers).expect("trimmed");
    assert!(!pruned.contains("b/is-odd"), "{pruned}");
    assert!(pruned.contains("sha512-a"), "{pruned}");
}

#[test]
fn keeps_pnpm_s_first_document_as_it_is() {
    let text = "---\nlockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    configDependencies: {}\n\npackages:\n\n  '@pnpm/exe@10.0.0':\n    resolution: {integrity: sha512-x}\n\n---\nlockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    dependencies:\n      is-number:\n        specifier: 7.0.0\n        version: 7.0.0\n\npackages:\n\n  is-number@7.0.0:\n    resolution: {integrity: sha512-y}\n\n  is-even@1.0.0:\n    resolution: {integrity: sha512-z}\n\nsnapshots:\n\n  is-number@7.0.0: {}\n\n  is-even@1.0.0: {}\n";
    let ranges = range("is-number", "7.0.0");
    let pruned = trimmed("pnpm-lock.yaml", text, &root(&ranges)).expect("trimmed");
    assert!(pruned.contains("'@pnpm/exe@10.0.0'"), "{pruned}");
    assert!(pruned.contains("sha512-y"), "{pruned}");
    assert!(!pruned.contains("is-even"), "{pruned}");
}

#[test]
fn keeps_the_entry_a_yarn_patch_starts_from() {
    let text = "__metadata:\n  version: 8\n  cacheKey: 10c0\n\n\"root@workspace:.\":\n  version: 0.0.0-use.local\n  resolution: \"root@workspace:.\"\n  dependencies:\n    is-odd: \"patch:is-odd@npm%3A3.0.1#~/.yarn/patches/is-odd.patch\"\n  languageName: unknown\n  linkType: soft\n\n\"is-odd@npm:3.0.1\":\n  version: 3.0.1\n  resolution: \"is-odd@npm:3.0.1\"\n  languageName: node\n  linkType: hard\n\n\"is-odd@patch:is-odd@npm%3A3.0.1#~/.yarn/patches/is-odd.patch\":\n  version: 3.0.1\n  resolution: \"is-odd@patch:is-odd@npm%3A3.0.1#~/.yarn/patches/is-odd.patch::version=3.0.1&hash=abc\"\n  languageName: node\n  linkType: hard\n";
    let ranges = range(
        "is-odd",
        "patch:is-odd@npm%3A3.0.1#~/.yarn/patches/is-odd.patch",
    );
    let pruned = trimmed("yarn.lock", text, &root(&ranges)).expect("trimmed");
    assert_eq!(pruned, text);
}

#[test]
fn follows_bun_s_nested_scoped_packages() {
    let text = r#"{
  "lockfileVersion": 1,
  "workspaces": {
    "": { "name": "root", "dependencies": { "@s/x": "1.0.0" } },
  },
  "packages": {
    "@s/dep": ["@s/dep@1.0.0", "", {}, "sha512-a"],
    "@s/x": ["@s/x@1.0.0", "", { "dependencies": { "dep": "2.0.0" } }, "sha512-b"],
    "dep": ["dep@2.0.0", "", {}, "sha512-c"],
  }
}
"#;
    let ranges = range("@s/x", "1.0.0");
    let pruned = trimmed("bun.lock", text, &root(&ranges)).expect("trimmed");
    assert!(pruned.contains("sha512-c"), "{pruned}");
    assert!(!pruned.contains("sha512-a"), "{pruned}");
}

#[test]
fn keeps_pnpm_entries_from_git_and_long_keys() {
    let long = "x".repeat(1100);
    let text = format!(
        "lockfileVersion: '6.0'\n\nimporters:\n\n  .:\n    dependencies:\n      is-positive:\n        specifier: github:kevva/is-positive\n        version: github.com/kevva/is-positive/97edff6\n      p:\n        specifier: 1.0.0\n        version: 1.0.0(q@{long})\n\npackages:\n\n  github.com/kevva/is-positive/97edff6:\n    resolution: {{tarball: https://codeload.github.com/kevva/is-positive/tar.gz/97edff6}}\n    name: is-positive\n    version: 3.1.0\n    dev: false\n\n  ? /p@1.0.0(q@{long})\n  : resolution: {{integrity: sha512-long}}\n    dev: false\n\n  /is-even@1.0.0:\n    resolution: {{integrity: sha512-even}}\n    dev: false\n"
    );
    let ranges = vec![
        (
            "is-positive".to_owned(),
            "github:kevva/is-positive".to_owned(),
        ),
        ("p".to_owned(), "1.0.0".to_owned()),
    ];
    let pruned = trimmed("pnpm-lock.yaml", &text, &root(&ranges)).expect("trimmed");
    assert!(pruned.contains("codeload.github.com"), "{pruned}");
    assert!(pruned.contains("sha512-long"), "{pruned}");
    assert!(!pruned.contains("is-even"), "{pruned}");
}

#[test]
fn leaves_dev_dependencies_out_of_a_manifest() {
    let text = "{\n  \"name\": \"a\",\n  \"dependencies\": { \"is-odd\": \"^3.0.0\" },\n  \"devDependencies\": { \"is-odd\": \"^3.0.0\", \"left-pad\": \"1.3.0\" },\n  \"scripts\": { \"build\": \"tsc\" }\n}\n";
    let Manifest { text, dev } = production_manifest(text).expect("the manifest parses");
    assert_eq!(dev.into_iter().collect::<Vec<_>>(), ["left-pad"]);
    assert!(!text.contains("devDependencies"), "{text}");
    let parsed: Value = serde_json::from_str(&text).expect("still JSON");
    assert_eq!(parsed["scripts"]["build"], "tsc");
    assert_eq!(parsed["dependencies"]["is-odd"], "^3.0.0");
}

#[test]
fn keeps_only_what_production_installs_need() {
    for (manager, file) in MANAGERS {
        let folder = fixture(manager);
        let text = fs::read_to_string(folder.join(file)).expect("the lockfile");
        let none = Vec::new();
        let a = ranges(&folder, "packages/a");
        let c = ranges(&folder, "packages/c");
        let importers = [
            Importer {
                path: ".",
                ranges: &none,
            },
            Importer {
                path: "packages/a",
                ranges: &a,
            },
            Importer {
                path: "packages/c",
                ranges: &c,
            },
        ];
        let pruned = production_lockfile(file, &text, &importers).expect("trimmed");
        for gone in ["devDependencies", "7.0.0", "is-even"] {
            assert!(!pruned.contains(gone), "{manager}: {gone}\n{pruned}");
        }
        assert!(pruned.contains("is-odd"), "{manager}");
        let uses = read(file, &pruned, &importers)
            .expect("still a lockfile")
            .uses;
        assert!(
            uses[1].iter().any(|used| used.starts_with("is-odd@")),
            "{manager}: {uses:?}"
        );
    }
}

#[test]
fn leaves_dev_dependencies_out_of_yarn_workspace_entries() {
    let text = "__metadata:\n  version: 8\n  cacheKey: 10c0\n\n\"a@workspace:packages/a\":\n  version: 0.0.0-use.local\n  resolution: \"a@workspace:packages/a\"\n  dependencies:\n    \"@s/kept\": \"npm:^1\"\n    left-pad: \"npm:1.3.0\"\n  dependenciesMeta:\n    left-pad:\n      built: false\n  languageName: unknown\n  linkType: soft\n\n\"@s/kept@npm:^1\":\n  version: 1.0.0\n  resolution: \"@s/kept@npm:1.0.0\"\n  languageName: node\n  linkType: hard\n\n\"left-pad@npm:1.3.0\":\n  version: 1.3.0\n  resolution: \"left-pad@npm:1.3.0\"\n  languageName: node\n  linkType: hard\n";
    let ranges = range("@s/kept", "^1");
    let importers = [Importer {
        path: "packages/a",
        ranges: &ranges,
    }];
    let pruned = production_lockfile("yarn.lock", text, &importers).expect("trimmed");
    assert!(!pruned.contains("left-pad"), "{pruned}");
    assert!(
        !pruned.contains("dependenciesMeta:\n  languageName"),
        "{pruned}"
    );
    assert!(pruned.contains("\"@s/kept@npm:1.0.0\""), "{pruned}");
}
