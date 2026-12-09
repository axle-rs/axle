use axle_package_manager::{IgnoredLockfiles, PackageManager};
use axle_test_utils::repo;

#[test]
fn prefers_the_package_manager_field_over_a_lockfile() {
    let dir = repo(&[("package-lock.json", "{}")]);
    assert_eq!(
        PackageManager::detect(dir.path(), &["yarn@4.19.0"], PackageManager::Npm),
        (PackageManager::Yarn, None)
    );
}

#[test]
fn uses_the_first_lockfile_and_names_the_others() {
    let dir = repo(&[
        ("yarn.lock", ""),
        ("bun.lock", ""),
        ("package-lock.json", "{}"),
    ]);
    assert_eq!(
        PackageManager::detect(dir.path(), &[], PackageManager::Npm),
        (
            PackageManager::Bun,
            Some(IgnoredLockfiles {
                used: "bun.lock",
                ignored: vec!["yarn.lock", "package-lock.json"],
            })
        )
    );
}

#[test]
fn falls_back_to_the_lockfile_for_an_unknown_field() {
    let dir = repo(&[("pnpm-lock.yaml", "")]);
    assert_eq!(
        PackageManager::detect(dir.path(), &["deno@2.0.0"], PackageManager::Npm).0,
        PackageManager::Pnpm
    );
}

#[test]
fn uses_the_fallback_without_a_lockfile() {
    let dir = repo(&[]);
    assert_eq!(
        PackageManager::detect(dir.path(), &[], PackageManager::Pnpm),
        (PackageManager::Pnpm, None)
    );
}

#[test]
fn finds_aube_and_nub_by_their_lockfiles() {
    for (file, manager) in [
        ("aube-lock.yaml", PackageManager::Aube),
        ("nub.lock", PackageManager::Nub),
    ] {
        let dir = repo(&[(file, "")]);
        assert_eq!(
            PackageManager::detect(dir.path(), &[], PackageManager::Npm),
            (manager, None)
        );
    }
}

#[test]
fn takes_nub_and_aube_from_the_package_manager_field() {
    let dir = repo(&[("pnpm-lock.yaml", "")]);
    for (declared, manager) in [
        ("nub", PackageManager::Nub),
        ("aube@1.4.0", PackageManager::Aube),
    ] {
        assert_eq!(
            PackageManager::detect(dir.path(), &[declared], PackageManager::Npm),
            (manager, None)
        );
    }
}

#[test]
fn lets_nub_and_aube_keep_another_lockfile() {
    for manager in [PackageManager::Nub, PackageManager::Aube] {
        assert!(manager.lockfiles().contains(&"pnpm-lock.yaml"));
        assert!(manager.lockfiles().contains(&"package-lock.json"));
    }
    assert_eq!(PackageManager::Aube.lockfiles()[0], "aube-lock.yaml");
}

#[test]
fn uses_the_first_package_manager_it_knows() {
    let dir = repo(&[]);
    assert_eq!(
        PackageManager::detect(
            dir.path(),
            &["deno", "bun@1.3.0", "npm"],
            PackageManager::Npm
        )
        .0,
        PackageManager::Bun
    );
}
