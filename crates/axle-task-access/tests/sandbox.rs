use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

use axle_task_access::Sandbox;
use axle_test_utils::{TempDir, read, repo};

#[cfg(windows)]
fn link(target: &Path, at: &Path) -> io::Result<()> {
    junction::create(target, at)
}

#[cfg(unix)]
fn link(target: &Path, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

fn files(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn installed() -> TempDir {
    let dir = repo(&[
        ("package.json", r#"{ "name": "root" }"#),
        ("pnpm-workspace.yaml", "packages:\n  - packages/*\n"),
        ("secret.txt", "s\n"),
        ("packages/app/package.json", r#"{ "name": "app" }"#),
        ("packages/app/src/a.txt", "a\n"),
        ("packages/app/notes.txt", "n\n"),
        ("packages/lib/package.json", r#"{ "name": "lib" }"#),
        ("packages/lib/dist/index.js", "lib\n"),
        ("node_modules/tool/index.js", "tool\n"),
        ("node_modules/@scope/kit/index.js", "kit\n"),
        ("node_modules/.bin/tool", "run\n"),
        ("node_modules/.cache/old.txt", "old\n"),
        ("node_modules/.modules.yaml", "layout\n"),
    ]);
    fs::create_dir_all(dir.path().join("packages/app/node_modules")).expect("a folder");
    link(
        &dir.path().join("packages/lib"),
        &dir.path().join("packages/app/node_modules/lib"),
    )
    .expect("a link");
    dir
}

#[test]
fn copies_only_the_files_named() {
    let dir = installed();
    let sandbox = Sandbox::new(
        dir.path(),
        &files(&["packages/app/src/a.txt", "package.json", "missing.txt"]),
    )
    .expect("a sandbox");
    let root = sandbox.root();
    assert!(!root.starts_with(dir.path()));
    assert_eq!(read(root, "packages/app/src/a.txt"), "a\n");
    assert_eq!(read(root, "package.json"), r#"{ "name": "root" }"#);
    assert!(!root.join("pnpm-workspace.yaml").exists());
    assert!(!root.join("secret.txt").exists());
    assert!(!root.join("missing.txt").exists());
    assert!(!root.join("packages/app/notes.txt").exists());
}

#[test]
fn copies_nothing_from_outside_the_repository() {
    let dir = repo(&[("outside.txt", "o\n"), ("repo/inside.txt", "i\n")]);
    let sandbox = Sandbox::new(
        &dir.path().join("repo"),
        &files(&["../outside.txt", "inside.txt"]),
    )
    .expect("a sandbox");
    let root = sandbox.root();
    assert_eq!(read(root, "inside.txt"), "i\n");
    assert!(
        !root
            .parent()
            .expect("a parent")
            .join("outside.txt")
            .exists()
    );
}

#[test]
fn links_installed_packages_but_not_their_caches() {
    let dir = installed();
    let sandbox = Sandbox::new(dir.path(), &files(&["packages/app/src/a.txt"])).expect("a sandbox");
    let root = sandbox.root();
    assert_eq!(read(root, "node_modules/tool/index.js"), "tool\n");
    assert_eq!(read(root, "node_modules/@scope/kit/index.js"), "kit\n");
    assert_eq!(read(root, "node_modules/.bin/tool"), "run\n");
    assert_eq!(read(root, "node_modules/.modules.yaml"), "layout\n");
    assert!(!root.join("node_modules/.cache").exists());
    fs::create_dir_all(root.join("node_modules/.cache")).expect("a folder");
    fs::write(root.join("node_modules/.cache/new.txt"), "new\n").expect("a file");
    assert!(!dir.path().join("node_modules/.cache/new.txt").exists());
}

#[test]
fn points_links_to_workspace_packages_at_the_copy() {
    let dir = installed();
    let sandbox = Sandbox::new(dir.path(), &files(&["packages/app/src/a.txt"])).expect("a sandbox");
    let root = sandbox.root();
    assert!(root.join("packages/app/node_modules/lib").is_dir());
    assert!(
        !root
            .join("packages/app/node_modules/lib/dist/index.js")
            .exists()
    );
    let with_lib = Sandbox::new(
        dir.path(),
        &files(&["packages/app/src/a.txt", "packages/lib/dist/index.js"]),
    )
    .expect("a sandbox");
    assert_eq!(
        read(
            with_lib.root(),
            "packages/app/node_modules/lib/dist/index.js"
        ),
        "lib\n"
    );
}

#[test]
fn removes_the_copy_without_touching_what_it_links_to() {
    let dir = installed();
    let sandbox = Sandbox::new(dir.path(), &files(&["packages/app/src/a.txt"])).expect("a sandbox");
    let root = sandbox.root().to_path_buf();
    drop(sandbox);
    assert!(!root.exists());
    assert_eq!(read(dir.path(), "node_modules/tool/index.js"), "tool\n");
    assert_eq!(
        read(dir.path(), "node_modules/@scope/kit/index.js"),
        "kit\n"
    );
    assert_eq!(read(dir.path(), "packages/lib/dist/index.js"), "lib\n");
    assert_eq!(read(dir.path(), "packages/app/src/a.txt"), "a\n");
}

#[test]
fn compares_files_as_if_the_copy_were_the_repository() {
    let dir = repo(&[("out.txt", "built in ROOT\n"), ("other.txt", "one\n")]);
    let sandbox = Sandbox::new(dir.path(), &BTreeSet::new()).expect("a sandbox");
    let real = dir.path().to_string_lossy().into_owned();
    fs::write(dir.path().join("out.txt"), format!("built in {real}\n")).expect("a file");
    let made = sandbox.root().to_string_lossy().into_owned();
    fs::write(sandbox.root().join("out.txt"), format!("built in {made}\n")).expect("a file");
    fs::write(sandbox.root().join("other.txt"), "two\n").expect("a file");
    assert!(sandbox.same("out.txt"));
    assert!(!sandbox.same("other.txt"));
    assert!(!sandbox.same("missing.txt"));
}
