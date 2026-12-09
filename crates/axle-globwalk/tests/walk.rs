use axle_globwalk::{Error, Found, Search, walk};
use axle_test_utils::{TempDir, repo};

fn search(dir: &TempDir, patterns: &[&str]) -> Result<Found<()>, Error> {
    let patterns: Vec<String> = patterns.iter().map(|&pattern| pattern.to_owned()).collect();
    let search = Search {
        patterns: &patterns,
        marker: "package.json",
    };
    walk(dir.path(), &search, |_, _| ())
}

fn folders(dir: &TempDir, patterns: &[&str]) -> Vec<String> {
    search(dir, patterns)
        .expect("the walk succeeds")
        .folders
        .into_iter()
        .map(|(path, ())| path.as_str().to_owned())
        .collect()
}

#[test]
fn matches_one_level_with_a_star_and_any_depth_with_two() {
    let dir = repo(&[
        ("apps/web/package.json", ""),
        ("apps/web/nested/package.json", ""),
        ("libs/a/b/package.json", ""),
    ]);
    assert_eq!(
        folders(&dir, &["apps/*", "libs/**"]),
        ["apps/web", "libs/a/b"]
    );
}

#[test]
fn only_returns_folders_with_the_marker_file() {
    let dir = repo(&[
        ("packages/a/package.json", ""),
        ("packages/b/readme.md", ""),
    ]);
    assert_eq!(folders(&dir, &["packages/*"]), ["packages/a"]);
}

#[test]
fn excludes_folders_matched_by_a_negated_pattern() {
    let dir = repo(&[
        ("packages/a/package.json", ""),
        ("packages/scratch/package.json", ""),
    ]);
    assert_eq!(
        folders(&dir, &["./packages/*", "!packages/scratch"]),
        ["packages/a"]
    );
}

#[test]
fn skips_the_given_folders_and_gitignored_ones() {
    let dir = repo(&[
        (".gitignore", "generated/\n"),
        ("packages/a/package.json", ""),
        ("packages/a/node_modules/dep/package.json", ""),
        ("generated/b/package.json", ""),
        (".git/modules/package.json", ""),
    ]);
    assert_eq!(folders(&dir, &["**"]), ["packages/a"]);
}

#[test]
fn searches_hidden_folders() {
    let dir = repo(&[(".config/tools/package.json", "")]);
    assert_eq!(folders(&dir, &["**"]), [".config/tools"]);
}

#[test]
fn orders_folders_by_path_folder_by_folder() {
    let dir = repo(&[
        ("packages/a-b/package.json", ""),
        ("packages/a/b/package.json", ""),
    ]);
    assert_eq!(
        folders(&dir, &["packages/**"]),
        ["packages/a/b", "packages/a-b"]
    );
}

#[test]
fn lists_the_patterns_that_matched_nothing() {
    let dir = repo(&[("packages/a/package.json", "")]);
    let found =
        search(&dir, &["packages/*", "tools/*", "!packages/old"]).expect("the walk succeeds");
    assert_eq!(found.unmatched, ["tools/*"]);
}

#[test]
fn reports_an_invalid_pattern() {
    let dir = repo(&[]);
    let error = search(&dir, &["packages/[a"]).expect_err("the pattern is broken");
    assert!(matches!(error, Error::InvalidPattern { pattern, .. } if pattern == "packages/[a"));
}

#[test]
fn passes_each_marker_file_and_folder_to_the_reader() {
    let dir = repo(&[("packages/a/package.json", "contents")]);
    let patterns = ["packages/*".to_owned()];
    let search = Search {
        patterns: &patterns,
        marker: "package.json",
    };
    let found = walk(dir.path(), &search, |path, folder| {
        (
            std::fs::read_to_string(path).expect("the marker is readable"),
            folder.join("package.json"),
        )
    })
    .expect("the walk succeeds");
    assert_eq!(found.folders.len(), 1);
    assert_eq!(
        found.folders[0].1,
        ("contents".to_owned(), "packages/a/package.json".to_owned())
    );
}

#[test]
fn still_finds_packages_behind_braces_and_double_stars_while_pruning() {
    let dir = repo(&[
        ("apps/web/package.json", ""),
        ("tools/cli/package.json", ""),
        ("packages/a/b/lib/package.json", ""),
        ("docs/site/package.json", ""),
    ]);
    assert_eq!(
        folders(&dir, &["{apps,tools}/*", "packages/**/lib"]),
        ["apps/web", "packages/a/b/lib", "tools/cli"]
    );
}

#[cfg(unix)]
mod unreadable {
    use axle_globwalk::Unreadable;
    use axle_test_utils::{Locked, repo};

    use super::search;

    #[test]
    fn never_reads_folders_no_pattern_can_reach() {
        let dir = repo(&[("packages/a/package.json", ""), ("data/db/file", "")]);
        let locked = Locked::folder(&dir.path().join("data"));
        let found = search(&dir, &["packages/*"]);
        drop(locked);
        let found = found.expect("the walk succeeds");
        assert_eq!(found.folders.len(), 1);
        assert_eq!(found.unreadable, []);
    }

    #[test]
    fn reports_folders_it_could_not_read_instead_of_failing() {
        let dir = repo(&[("packages/a/package.json", ""), ("data/db/file", "")]);
        let Some(locked) = Locked::folder(&dir.path().join("data")) else {
            return;
        };
        let found = search(&dir, &["**"]);
        drop(locked);
        let found = found.expect("the walk succeeds");
        assert_eq!(found.folders.len(), 1);
        assert!(
            matches!(found.unreadable.as_slice(), [Unreadable { folder, .. }] if folder == "data"),
            "{:?}",
            found.unreadable
        );
    }
}

#[test]
fn reports_patterns_too_complex_to_match_together() {
    let dir = repo(&[]);
    let pattern = format!("packages/{}*", "?".repeat(20_000));
    let patterns = vec![pattern.as_str(); 40];
    let error = search(&dir, &patterns).expect_err("the patterns are too complex");
    assert!(matches!(error, Error::TooComplex { .. }), "{error}");
}

#[cfg(target_os = "linux")]
#[test]
fn reports_folders_whose_names_are_not_unicode() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let dir = repo(&[("packages/a/package.json", "")]);
    let odd = dir
        .path()
        .join("packages")
        .join(OsStr::from_bytes(b"caf\xe9"));
    std::fs::create_dir(&odd).expect("the folder is created");
    std::fs::write(odd.join("package.json"), "").expect("the file is written");
    let found = search(&dir, &["packages/*"]).expect("the walk succeeds");
    assert_eq!(found.folders.len(), 1);
    assert_eq!(found.unreadable[0].reason, "its name isn't valid Unicode");
}

#[test]
fn never_leaves_the_root_for_a_pattern_that_points_outside() {
    let dir = repo(&[
        ("repo/packages/a/package.json", ""),
        ("other/b/package.json", ""),
    ]);
    let patterns = ["packages/*".to_owned(), "../other/*".to_owned()];
    let search = Search {
        patterns: &patterns,
        marker: "package.json",
    };
    let found = walk(&dir.path().join("repo"), &search, |_, _| ()).expect("the walk succeeds");
    assert_eq!(found.folders.len(), 1);
    assert_eq!(found.folders[0].0.as_str(), "packages/a");
    assert_eq!(found.unmatched, ["../other/*"]);
}
