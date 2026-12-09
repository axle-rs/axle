use std::fs;
use std::path::Path;

use axle_paths::RelativePath;
use axle_scm::{
    Changes, Comparison, Error, Reference, Source, blobs, changes, index, read_at_base,
    read_at_head,
};
use axle_test_utils::{TempDir, commit, git, git_repo, repo, write};

fn on_branch(files: &[(&str, &str)]) -> TempDir {
    let dir = git_repo(files);
    let _ = git(dir.path(), &["switch", "--quiet", "-c", "feature"]);
    dir
}

fn base(name: &str) -> Comparison {
    Comparison {
        base: Some(Reference {
            name: name.to_owned(),
            source: Source::Option("--base"),
        }),
        head: None,
    }
}

fn found(root: &Path, comparison: &Comparison) -> Changes {
    changes(root, comparison).expect("the changes are found")
}

fn files(changes: &Changes) -> Vec<&str> {
    changes.files.iter().map(RelativePath::as_str).collect()
}

#[test]
fn finds_committed_staged_unstaged_and_untracked_files() {
    let dir = on_branch(&[("a/one.txt", "1"), ("b/two.txt", "2"), ("c/three.txt", "3")]);
    write(dir.path(), &[("a/one.txt", "changed")]);
    commit(dir.path(), "committed");
    write(dir.path(), &[("b/two.txt", "staged")]);
    let _ = git(dir.path(), &["add", "b/two.txt"]);
    write(
        dir.path(),
        &[("c/three.txt", "unstaged"), ("d/new file é.txt", "new")],
    );
    let changes = found(dir.path(), &Comparison::default());
    assert_eq!(
        files(&changes),
        ["a/one.txt", "b/two.txt", "c/three.txt", "d/new file é.txt"]
    );
    assert_eq!((changes.base.as_str(), changes.shallow), ("main", false));
}

#[test]
fn counts_a_renamed_file_at_both_paths_and_a_deleted_one() {
    let dir = on_branch(&[("a/one.txt", "1"), ("b/two.txt", "2")]);
    let _ = git(dir.path(), &["mv", "a/one.txt", "b/one.txt"]);
    let _ = git(dir.path(), &["rm", "--quiet", "b/two.txt"]);
    commit(dir.path(), "moved");
    assert_eq!(
        files(&found(dir.path(), &Comparison::default())),
        ["a/one.txt", "b/one.txt", "b/two.txt"]
    );
}

#[test]
fn compares_from_where_the_branch_left_the_base() {
    let dir = git_repo(&[("a.txt", "1")]);
    let _ = git(dir.path(), &["switch", "--quiet", "-c", "feature"]);
    write(dir.path(), &[("feature.txt", "f")]);
    commit(dir.path(), "feature");
    let _ = git(dir.path(), &["switch", "--quiet", "main"]);
    write(dir.path(), &[("later-on-main.txt", "m")]);
    commit(dir.path(), "main moves on");
    let _ = git(dir.path(), &["switch", "--quiet", "feature"]);
    assert_eq!(
        files(&found(dir.path(), &Comparison::default())),
        ["feature.txt"]
    );
}

#[test]
fn compares_two_commits_without_the_working_tree() {
    let dir = on_branch(&[("a.txt", "1")]);
    write(dir.path(), &[("committed.txt", "c")]);
    commit(dir.path(), "committed");
    write(dir.path(), &[("untracked.txt", "u"), ("a.txt", "unstaged")]);
    let mut comparison = base("main");
    comparison.head = Some(Reference {
        name: "feature".to_owned(),
        source: Source::Option("--head"),
    });
    let changes = found(dir.path(), &comparison);
    assert_eq!(files(&changes), ["committed.txt"]);
    assert_eq!(changes.head.as_deref(), Some("feature"));
}

#[test]
fn falls_back_to_master_when_there_is_no_main() {
    let dir = git_repo(&[("a.txt", "1")]);
    let _ = git(dir.path(), &["branch", "--quiet", "-m", "master"]);
    write(dir.path(), &[("b.txt", "2")]);
    let changes = found(dir.path(), &Comparison::default());
    assert_eq!(
        (changes.base.as_str(), files(&changes)),
        ("master", vec!["b.txt"])
    );
}

#[test]
fn says_when_there_is_no_default_base() {
    let dir = git_repo(&[("a.txt", "1")]);
    let _ = git(dir.path(), &["branch", "--quiet", "-m", "trunk"]);
    let error = changes(dir.path(), &Comparison::default()).expect_err("there is no base");
    assert!(
        matches!(error, Error::NoDefaultBase { shallow: false }),
        "{error}"
    );
}

#[test]
fn compares_with_the_default_branch_of_origin() {
    let origin = git_repo(&[("a.txt", "1")]);
    let _ = git(origin.path(), &["branch", "--quiet", "-m", "trunk"]);
    let clones = repo(&[]);
    let _ = git(
        clones.path(),
        &[
            "clone",
            "--quiet",
            &origin.path().display().to_string(),
            "clone",
        ],
    );
    let clone = clones.path().join("clone");
    let _ = git(&clone, &["switch", "--quiet", "-c", "feature"]);
    write(&clone, &[("b.txt", "2")]);
    let changes = found(&clone, &Comparison::default());
    assert_eq!(
        (changes.base.as_str(), files(&changes)),
        ("trunk", vec!["b.txt"])
    );
}

#[test]
fn names_a_reference_that_does_not_exist_and_where_it_came_from() {
    let dir = git_repo(&[("a.txt", "1")]);
    let error = changes(dir.path(), &base("develop")).expect_err("develop doesn't exist");
    assert_eq!(
        error.to_string(),
        "there is no branch, tag or commit named develop (from --base)"
    );
    assert!(error.hint().contains("git fetch origin develop"));
}

#[test]
fn says_when_the_history_is_too_short() {
    let origin = git_repo(&[("a.txt", "1")]);
    let _ = git(origin.path(), &["switch", "--quiet", "-c", "feature"]);
    for step in ["one", "two"] {
        write(origin.path(), &[(step, step)]);
        commit(origin.path(), step);
    }
    let _ = git(origin.path(), &["switch", "--quiet", "main"]);
    write(origin.path(), &[("main.txt", "m")]);
    commit(origin.path(), "main moves on");
    let clones = repo(&[]);
    let url = format!(
        "file:///{}",
        origin
            .path()
            .display()
            .to_string()
            .replace('\\', "/")
            .trim_start_matches('/')
    );
    let _ = git(
        clones.path(),
        &[
            "clone",
            "--quiet",
            "--depth",
            "1",
            "--no-single-branch",
            "--branch",
            "feature",
            &url,
            "shallow",
        ],
    );
    let changes = found(&clones.path().join("shallow"), &base("origin/main"));
    assert!(changes.shallow);
    assert_eq!(changes.files, Vec::<RelativePath>::new());
    let error = changes_error(&clones.path().join("shallow"), "origin/develop");
    assert!(
        matches!(error, Error::MissingReference { shallow: true, .. }),
        "{error}"
    );
}

fn changes_error(root: &Path, name: &str) -> Error {
    let mut comparison = base(name);
    comparison.base = comparison.base.map(|reference| Reference {
        source: Source::PullRequest,
        ..reference
    });
    changes(root, &comparison).expect_err("the reference is missing")
}

#[test]
fn keeps_paths_relative_to_a_root_below_the_repository() {
    let dir = on_branch(&[("outside.txt", "1"), ("app/inside.txt", "2")]);
    write(
        dir.path(),
        &[
            ("outside.txt", "changed"),
            ("app/inside.txt", "changed"),
            ("app/new.txt", "n"),
        ],
    );
    assert_eq!(
        files(&found(&dir.path().join("app"), &Comparison::default())),
        ["inside.txt", "new.txt"]
    );
}

#[test]
fn says_when_the_folder_is_not_a_repository() {
    let dir = repo(&[("a.txt", "1")]);
    let error = changes(dir.path(), &base("main")).expect_err("not a repository");
    assert!(matches!(error, Error::NotARepository { .. }), "{error}");
}

#[test]
fn takes_the_base_from_options_then_variables_then_the_pull_request() {
    let variables = |name: &str| match name {
        "AXLE_SCM_BASE" => Some("release".to_owned()),
        "AXLE_SCM_HEAD" => Some(String::new()),
        "GITHUB_BASE_REF" => Some("main".to_owned()),
        _ => None,
    };
    let from_variable = Comparison::new(None, None, variables);
    assert_eq!(
        from_variable.base,
        Some(Reference {
            name: "release".to_owned(),
            source: Source::Variable("AXLE_SCM_BASE"),
        })
    );
    assert_eq!(from_variable.head, None);
    let from_option = Comparison::new(Some("v1".to_owned()), None, variables);
    assert_eq!(
        from_option.base.map(|base| base.name),
        Some("v1".to_owned())
    );
    let pull_request = Comparison::new(None, None, |name| {
        (name == "GITHUB_BASE_REF").then(|| "main".to_owned())
    });
    assert_eq!(
        pull_request.base,
        Some(Reference {
            name: "origin/main".to_owned(),
            source: Source::PullRequest,
        })
    );
    for (name, value) in [
        ("CI_MERGE_REQUEST_TARGET_BRANCH_NAME", "develop"),
        ("BITBUCKET_PR_DESTINATION_BRANCH", "develop"),
        ("SYSTEM_PULLREQUEST_TARGETBRANCH", "refs/heads/develop"),
        ("BUILDKITE_PULL_REQUEST_BASE_BRANCH", "develop"),
    ] {
        let found = Comparison::new(None, None, |asked| {
            (asked == name).then(|| value.to_owned())
        });
        assert_eq!(
            found.base.map(|base| base.name),
            Some("origin/develop".to_owned()),
            "{name}"
        );
    }
}

#[test]
fn reads_a_file_at_the_merge_base_and_at_the_head() {
    let dir = on_branch(&[("app/lock.txt", "before")]);
    write(dir.path(), &[("app/lock.txt", "after")]);
    let root = dir.path().join("app");
    let changes = found(&root, &Comparison::default());
    assert_eq!(
        read_at_base(&root, &changes, "lock.txt")
            .expect("readable")
            .as_deref(),
        Some("before")
    );
    assert_eq!(
        read_at_head(&root, &changes, "lock.txt")
            .expect("readable")
            .as_deref(),
        Some("after")
    );
    assert_eq!(
        read_at_base(&root, &changes, "none.txt").expect("readable"),
        None
    );
    fs::remove_file(root.join("lock.txt")).expect("the file is removed");
    assert_eq!(
        read_at_head(&root, &changes, "lock.txt").expect("readable"),
        None
    );
}

fn listed(paths: &[RelativePath]) -> Vec<&str> {
    paths.iter().map(RelativePath::as_str).collect()
}

#[test]
fn reads_the_index_with_changed_untracked_and_removed_files() {
    let dir = git_repo(&[
        ("a/one.txt", "1"),
        ("a/two.txt", "2"),
        ("b/three.txt", "3"),
        (".gitignore", "dist/\n"),
    ]);
    write(
        dir.path(),
        &[
            ("a/one.txt", "changed"),
            ("c/new.txt", "new"),
            ("dist/out.js", "ignored"),
        ],
    );
    fs::remove_file(dir.path().join("b/three.txt")).expect("the file is removed");
    let index = index(dir.path()).expect("the index is read");
    let tracked: Vec<&str> = index
        .files
        .iter()
        .map(|tracked| tracked.path.as_str())
        .collect();
    assert_eq!(
        tracked,
        [".gitignore", "a/one.txt", "a/two.txt", "b/three.txt"]
    );
    assert!(
        index
            .files
            .iter()
            .all(|tracked| tracked.id.len() == 40 && !tracked.executable)
    );
    assert_eq!(listed(&index.changed), ["a/one.txt", "c/new.txt"]);
    assert_eq!(listed(&index.removed), ["b/three.txt"]);
}

#[test]
fn reads_the_index_below_the_top_of_the_repository() {
    let dir = git_repo(&[("outside.txt", "1"), ("inner/a.txt", "2")]);
    write(dir.path(), &[("inner/b.txt", "3")]);
    let index = index(&dir.path().join("inner")).expect("the index is read");
    let tracked: Vec<&str> = index
        .files
        .iter()
        .map(|tracked| tracked.path.as_str())
        .collect();
    assert_eq!(tracked, ["a.txt"]);
    assert_eq!(listed(&index.changed), ["b.txt"]);
}

#[test]
fn reads_the_executable_bit_from_the_index() {
    let dir = git_repo(&[("run.sh", "echo hi"), ("a.txt", "1")]);
    let _ = git(dir.path(), &["update-index", "--chmod=+x", "run.sh"]);
    let index = index(dir.path()).expect("the index is read");
    let executable: Vec<&str> = index
        .files
        .iter()
        .filter(|tracked| tracked.executable)
        .map(|tracked| tracked.path.as_str())
        .collect();
    assert_eq!(executable, ["run.sh"]);
}

#[test]
fn hashes_files_as_git_would_store_them_in_one_call() {
    let dir = git_repo(&[("a.txt", "1")]);
    let _ = git(dir.path(), &["config", "core.autocrlf", "true"]);
    write(
        dir.path(),
        &[("with space.txt", "a\r\nb\r\n"), ("plain.txt", "a\nb\n")],
    );
    let ids = blobs(dir.path(), &["with space.txt", "plain.txt"]).expect("the files are hashed");
    let plain = git(dir.path(), &["hash-object", "--no-filters", "plain.txt"]);
    assert_eq!(ids, [plain.trim(), plain.trim()]);
    assert_eq!(
        blobs(dir.path(), &[]).expect("nothing to hash"),
        Vec::<String>::new()
    );
    assert!(blobs(dir.path(), &["missing.txt"]).is_err());
}

#[test]
fn says_when_the_index_is_outside_a_repository() {
    let dir = repo(&[("a.txt", "1")]);
    assert!(matches!(
        index(dir.path()),
        Err(Error::NotARepository { .. })
    ));
}

#[test]
fn takes_a_reference_that_starts_with_a_dash_as_a_name() {
    let dir = git_repo(&[("a.txt", "1")]);
    write(dir.path(), &[("a.txt", "changed")]);
    let error = changes(dir.path(), &base("--output=leaked.txt")).expect_err("no such reference");
    assert!(matches!(error, Error::MissingReference { .. }), "{error}");
    assert!(!dir.path().join("leaked.txt").exists());
}
