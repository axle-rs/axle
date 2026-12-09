use std::fs;
use std::path::Path;

use axle_test_utils::{TempDir, axle, commit, copy, git, read, repo, stderr, stdout, write};

const MANAGERS: [(&str, &str); 5] = [
    ("pnpm", "pnpm-lock.yaml"),
    ("npm", "package-lock.json"),
    ("yarn1", "yarn.lock"),
    ("yarn4", "yarn.lock"),
    ("bun", "bun.lock"),
];

fn fixture(manager: &str) -> TempDir {
    let dir = repo(&[]);
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/lockfiles")
            .join(manager)
            .join("before"),
        dir.path(),
    );
    write(
        dir.path(),
        &[
            (".gitignore", "node_modules\nout\n"),
            (".npmrc", "save-exact=true\n"),
            ("tools/release.sh", "echo release\n"),
            ("packages/a/src/index.js", "export const a = 1\n"),
            ("packages/a/node_modules/x/index.js", "ignored\n"),
            ("packages/b/src/index.js", "export const b = 2\n"),
            ("packages/c/src/index.js", "export { a } from 'a'\n"),
        ],
    );
    let _ = git(dir.path(), &["init", "--quiet"]);
    commit(dir.path(), "start");
    dir
}

#[test]
fn keeps_a_package_what_it_needs_and_their_part_of_the_lockfile() {
    for (manager, lockfile) in MANAGERS {
        let dir = fixture(manager);
        write(dir.path(), &[("packages/c/notes.md", "not committed\n")]);
        let output = axle!(dir.path(), &["prune", "c"]);
        assert!(output.status.success(), "{manager}: {}", stderr(&output));
        assert!(
            stdout(&output).starts_with("Wrote a, c into out: "),
            "{manager}: {}",
            stdout(&output)
        );
        let out = dir.path().join("out");
        for kept in [
            "package.json",
            ".npmrc",
            ".gitignore",
            "packages/a/package.json",
            "packages/a/src/index.js",
            "packages/c/package.json",
            "packages/c/src/index.js",
            "packages/c/notes.md",
        ] {
            assert!(out.join(kept).is_file(), "{manager}: {kept}");
        }
        for gone in ["packages/b", "tools", "packages/a/node_modules", ".git"] {
            assert!(!out.join(gone).exists(), "{manager}: {gone}");
        }
        let trimmed = read(&out, lockfile);
        assert!(trimmed.contains("is-odd"), "{manager}\n{trimmed}");
        assert!(!trimmed.contains("is-even"), "{manager}\n{trimmed}");
        assert!(read(dir.path(), lockfile).contains("is-even"), "{manager}");
    }
}

#[test]
fn leaves_dev_dependencies_out_for_production() {
    for (manager, lockfile) in MANAGERS {
        let dir = fixture(manager);
        let output = axle!(dir.path(), &["prune", "c", "--production"]);
        assert!(output.status.success(), "{manager}: {}", stderr(&output));
        assert!(
            stdout(&output).ends_with(", without devDependencies.\n"),
            "{manager}: {}",
            stdout(&output)
        );
        let out = dir.path().join("out");
        let manifest = read(&out, "package.json");
        assert!(
            !manifest.contains("devDependencies"),
            "{manager}: {manifest}"
        );
        assert!(manifest.contains("\"workspaces\""), "{manager}: {manifest}");
        let trimmed = read(&out, lockfile);
        assert!(!trimmed.contains("7.0.0"), "{manager}: {trimmed}");
        assert!(trimmed.contains("is-odd"), "{manager}: {trimmed}");
    }
}

#[test]
fn splits_what_installing_needs_from_the_rest_for_docker() {
    let dir = fixture("pnpm");
    let output = axle!(dir.path(), &["prune", "c", "--docker", "--out", "image"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("what installing needs in json, and all"),
        "{}",
        stdout(&output)
    );
    let json = dir.path().join("image/json");
    for kept in [
        "package.json",
        "pnpm-workspace.yaml",
        "pnpm-lock.yaml",
        ".npmrc",
        "packages/a/package.json",
        "packages/c/package.json",
    ] {
        assert!(json.join(kept).is_file(), "{kept}");
    }
    for gone in ["packages/a/src", ".gitignore", "packages/b"] {
        assert!(!json.join(gone).exists(), "{gone}");
    }
    let full = dir.path().join("image/full");
    assert!(full.join("packages/a/src/index.js").is_file());
    assert_eq!(read(&json, "pnpm-lock.yaml"), read(&full, "pnpm-lock.yaml"));
}

#[test]
fn writes_only_into_a_new_or_empty_folder_outside_the_repository() {
    let dir = fixture("npm");
    write(dir.path(), &[("out/old.txt", "left alone\n")]);
    let output = axle!(dir.path(), &["prune", "c"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("out isn't an empty folder"),
        "{}",
        stderr(&output)
    );
    assert_eq!(read(dir.path(), "out/old.txt"), "left alone\n");

    for folder in [
        ".",
        "..",
        ".git/pruned",
        ".git./pruned",
        "missing/..",
        "missing/../..",
    ] {
        let output = axle!(dir.path(), &["prune", "c", "--out", folder]);
        assert_eq!(output.status.code(), Some(1), "{folder}");
        assert!(
            stderr(&output).contains("can't hold the pruned copy"),
            "{folder}: {}",
            stderr(&output)
        );
    }
    assert!(!dir.path().join(".git/pruned").exists());

    fs::create_dir(dir.path().join("empty")).expect("a folder");
    let output = axle!(dir.path(), &["prune", "a", "--out", "empty"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(dir.path().join("empty/packages/a/package.json").is_file());
    assert!(!dir.path().join("empty/packages/c").exists());

    let output = axle!(dir.path(), &["prune", "d", "--out", "other"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("there is no package named d"),
        "{}",
        stderr(&output)
    );
    assert!(!dir.path().join("other").exists());
}

#[test]
fn refuses_bun_s_binary_lockfile() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        ("packages/a/package.json", r#"{ "name": "a" }"#),
    ]);
    fs::write(dir.path().join("bun.lockb"), [0xff, 0xfe, 0x00, 0x01]).expect("the lockfile");
    let output = axle!(dir.path(), &["prune", "a"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output)
            .contains("couldn't trim bun.lockb: Axle doesn't read Bun's older binary lockfile"),
        "{}",
        stderr(&output)
    );
    assert!(stderr(&output).contains("bun install --save-text-lockfile"));
    assert!(!dir.path().join("out").exists());
}

#[test]
fn leaves_out_yarn_s_cache_and_what_links_lead_outside_the_repository() {
    let dir = fixture("yarn4");
    write(
        dir.path(),
        &[
            (".yarn/releases/yarn.cjs", "release\n"),
            (".yarn/cache/is-odd.zip", "cache\n"),
            (".yarn/install-state.gz", "state\n"),
        ],
    );
    #[cfg(unix)]
    {
        let outside = repo(&[("secret.txt", "secret\n")]);
        std::os::unix::fs::symlink(
            outside.path().join("secret.txt"),
            dir.path().join("packages/a/secret.txt"),
        )
        .expect("a link");
        std::os::unix::fs::symlink("src/index.js", dir.path().join("packages/a/index.js"))
            .expect("a link");
        write(
            dir.path(),
            &[
                (".gitignore", "node_modules\nout\n.env.local\n"),
                (".env.local", "TOKEN=1\n"),
            ],
        );
        std::os::unix::fs::symlink("../../.env.local", dir.path().join("packages/a/.env"))
            .expect("a link");
    }
    commit(dir.path(), "more");
    let output = axle!(dir.path(), &["prune", "c"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let out = dir.path().join("out");
    assert!(out.join(".yarn/releases/yarn.cjs").is_file());
    assert!(!out.join(".yarn/cache").exists());
    assert!(!out.join(".yarn/install-state.gz").exists());
    #[cfg(unix)]
    {
        assert!(!out.join("packages/a/secret.txt").exists());
        assert!(!out.join("packages/a/.env").exists());
        assert!(!out.join(".env.local").exists());
        assert_eq!(read(&out, "packages/a/index.js"), "export const a = 1\n");
    }
}

#[test]
fn follows_projects_and_implicit_dependencies() {
    let dir = fixture("pnpm");
    write(
        dir.path(),
        &[
            ("axle.toml", "projects = [\"services/*\"]\n"),
            (
                "services/api/axle.toml",
                "name = \"api\"\nimplicitDependencies = [\"b\"]\n",
            ),
            ("services/api/main.go", "package main\n"),
        ],
    );
    commit(dir.path(), "api");
    let output = axle!(dir.path(), &["prune", "api"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let out = dir.path().join("out");
    assert!(out.join("services/api/main.go").is_file());
    assert!(out.join("packages/b/src/index.js").is_file());
    assert!(!out.join("packages/a").exists());
    assert!(read(&out, "pnpm-lock.yaml").contains("is-even"));
}

#[test]
fn keeps_the_presets_and_plugins_axle_toml_reads_from_the_repository() {
    let dir = fixture("pnpm");
    write(
        dir.path(),
        &[
            (
                "axle.toml",
                "extends = [\"./config/axle.toml\"]\n\n[plugins.local]\nsource = \"./tools/local\"\n",
            ),
            (
                "config/axle.toml",
                "[tasks.build]\ndependsOn = [\"^build\"]\n",
            ),
            ("config/notes.md", "not read by axle.toml\n"),
            (
                "tools/local/axle-plugin.toml",
                "name = \"local\"\nprotocol = 1\ngenerators = \"generators\"\n",
            ),
            (
                "tools/local/generators/note/generator.toml",
                "description = \"A note\"\n",
            ),
            ("tools/local/generators/note/files/note.md", "note\n"),
        ],
    );
    commit(dir.path(), "settings");
    let output = axle!(dir.path(), &["prune", "c"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let out = dir.path().join("out");
    for kept in [
        "axle.toml",
        "config/axle.toml",
        "tools/local/axle-plugin.toml",
        "tools/local/generators/note/generator.toml",
        "tools/local/generators/note/files/note.md",
    ] {
        assert!(out.join(kept).is_file(), "{kept}");
    }
    for gone in ["config/notes.md", "tools/release.sh"] {
        assert!(!out.join(gone).exists(), "{gone}");
    }
    let listed = axle!(&out, &["list"]);
    assert!(listed.status.success(), "{}", stderr(&listed));
}
