use std::path::Path;

use axle_test_utils::{
    Server, TempDir, axle, commit, git, git_identity, git_repo, read, stderr, stdout, write,
};

const ROOT: &str = r#"{ "name": "shop", "private": true, "workspaces": ["packages/*"] }"#;
const TODAY: &str = "1796428800";

fn release(dir: &Path, args: &[&str], extra: &[(&str, &str)]) -> std::process::Output {
    let identity = git_identity(dir);
    let mut env: Vec<(&str, &str)> = identity
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    env.push(("SOURCE_DATE_EPOCH", TODAY));
    env.extend_from_slice(extra);
    let mut all = vec!["release"];
    all.extend_from_slice(args);
    axle!(dir, &all, &env)
}

fn shop() -> TempDir {
    let dir = git_repo(&[
        ("package.json", ROOT),
        (".gitignore", ".gitconfig-for-tests\n"),
        (
            "packages/ui/package.json",
            "{\n  \"name\": \"ui\",\n  \"version\": \"1.0.0\"\n}\n",
        ),
        (
            "packages/web/package.json",
            "{\n  \"name\": \"web\",\n  \"version\": \"2.1.0\",\n  \"dependencies\": {\n    \"ui\": \"^1.0.0\"\n  }\n}\n",
        ),
        (
            "packages/docs/package.json",
            r#"{ "name": "docs", "version": "0.1.0", "private": true }"#,
        ),
        (
            "packages/app/package.json",
            "{\n  \"name\": \"app\",\n  \"private\": true,\n  \"dependencies\": {\n    \"ui\": \"^1.0.0\"\n  }\n}\n",
        ),
    ]);
    for tag in ["ui@1.0.0", "web@2.1.0", "docs@0.1.0"] {
        let _ = git(dir.path(), &["tag", tag]);
    }
    write(dir.path(), &[("packages/ui/src/button.ts", "export {}\n")]);
    commit(dir.path(), "feat(ui): buttons take an icon");
    write(dir.path(), &[("packages/docs/index.md", "# Docs\n")]);
    commit(dir.path(), "docs: start the docs");
    dir
}

#[test]
fn releases_what_the_commits_call_for() {
    let dir = shop();
    let output = release(dir.path(), &["--dry-run"], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let shown = stdout(&output);
    for expected in [
        "ui   1.0.0 to 1.1.0",
        "web  2.1.0 to 2.1.1",
        "packages/ui/CHANGELOG.md\n## 1.1.0 (2026-12-05)\n\n### Features\n\n- buttons take an icon",
        "### Other changes\n\n- Updated dependencies",
        "Nothing was written, because of --dry-run.",
    ] {
        assert!(shown.contains(expected), "{expected}\n{shown}");
    }
    assert!(!shown.contains("docs"), "{shown}");
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");

    let output = release(dir.path(), &[], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Run git push --follow-tags, then axle release publish."),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        read(dir.path(), "packages/web/package.json"),
        "{\n  \"name\": \"web\",\n  \"version\": \"2.1.1\",\n  \"dependencies\": {\n    \"ui\": \"^1.1.0\"\n  }\n}\n"
    );
    assert_eq!(
        read(dir.path(), "packages/app/package.json"),
        "{\n  \"name\": \"app\",\n  \"private\": true,\n  \"dependencies\": {\n    \"ui\": \"^1.1.0\"\n  }\n}\n"
    );
    assert_eq!(
        read(dir.path(), "packages/ui/CHANGELOG.md"),
        "# Changelog\n\n## 1.1.0 (2026-12-05)\n\n### Features\n\n- buttons take an icon\n"
    );
    assert_eq!(
        git(dir.path(), &["log", "-1", "--format=%s"]).trim(),
        "chore(release): ui@1.1.0, web@2.1.1"
    );
    assert_eq!(
        git(dir.path(), &["tag", "--points-at", "HEAD"]),
        "ui@1.1.0\nweb@2.1.1\n"
    );
    assert_eq!(
        git(dir.path(), &["cat-file", "-t", "ui@1.1.0"]).trim(),
        "tag"
    );

    let output = release(dir.path(), &[], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).starts_with("Nothing to release"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn refuses_to_release_over_changes_that_arent_committed() {
    let dir = shop();
    write(
        dir.path(),
        &[("packages/ui/src/button.ts", "export const a = 1\n")],
    );
    let output = release(dir.path(), &[], &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("the repository has changes that aren't committed"),
        "{}",
        stderr(&output)
    );
    assert!(read(dir.path(), "packages/ui/package.json").contains("1.0.0"));

    let dir = fixed();
    let output = release(dir.path(), &["add", "b=patch", "-m", "Fix"], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let output = release(dir.path(), &[], &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("change files in .changes too"),
        "{}",
        stderr(&output)
    );
    assert!(dir.path().join(".changes/fix.md").exists());
    assert!(read(dir.path(), "Cargo.toml").contains("0.3.0"));
}

#[test]
fn refuses_a_package_whose_name_cant_be_a_tag() {
    let dir = git_repo(&[
        ("package.json", r#"{ "name": "a~b", "version": "1.0.0" }"#),
        (".gitignore", ".gitconfig-for-tests\n"),
    ]);
    write(dir.path(), &[("index.js", "export {}\n")]);
    commit(dir.path(), "feat: start");
    let output = release(dir.path(), &[], &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("a~b@1.1.0 can't be a Git tag"),
        "{}",
        stderr(&output)
    );
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
    assert_eq!(git(dir.path(), &["log", "--format=%s"]).lines().count(), 2);
}

const LOCK: &str = "version = 4\n\n[[package]]\nname = \"shop\"\nversion = \"0.3.0\"\ndependencies = [\n \"log\",\n]\n\n[[package]]\nname = \"log\"\nversion = \"0.3.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n";

fn fixed() -> TempDir {
    git_repo(&[
        ("package.json", ROOT),
        (
            "axle.toml",
            "[release]\nmode = \"fixed\"\nversions = \"changes\"\nalsoUpdate = [\"Cargo.toml\"]\nhosting = \"github\"\n",
        ),
        (
            "Cargo.toml",
            "[package]\nversion = \"0.3.0\"\n\n[dependencies]\nlog = { version = \"10.3.0\" }\n",
        ),
        ("Cargo.lock", LOCK),
        (
            "packages/a/package.json",
            r#"{ "name": "@acme/a", "version": "0.3.0" }"#,
        ),
        (
            "packages/b/package.json",
            r#"{ "name": "b", "version": "0.2.0", "private": true, "dependencies": { "@acme/a": "workspace:^" } }"#,
        ),
        (".gitignore", ".gitconfig-for-tests\n"),
    ])
}

#[test]
fn releases_change_files_with_one_version_for_every_package() {
    let dir = fixed();
    let output = release(
        dir.path(),
        &["add", "@acme/a=minor", "--message", "Starts twice as fast."],
        &[],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        read(dir.path(), ".changes/starts-twice-as-fast.md"),
        "---\n\"@acme/a\": minor\n---\n\nStarts twice as fast.\n"
    );
    let output = release(dir.path(), &["add", "c=major", "-m", "Gone"], &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("there is no package named c"),
        "{}",
        stderr(&output)
    );
    commit(dir.path(), "feat: start twice as fast");

    let output = release(dir.path(), &[], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        read(dir.path(), "Cargo.toml"),
        "[package]\nversion = \"0.3.1\"\n\n[dependencies]\nlog = { version = \"10.3.0\" }\n"
    );
    assert_eq!(
        read(dir.path(), "Cargo.lock"),
        LOCK.replacen("0.3.0", "0.3.1", 1)
    );
    assert!(read(dir.path(), "packages/b/package.json").contains("\"version\": \"0.3.1\""));
    assert!(read(dir.path(), "packages/b/package.json").contains("\"workspace:^\""));
    assert_eq!(
        read(dir.path(), "CHANGELOG.md"),
        "# Changelog\n\n## 0.3.1 (2026-12-05)\n\n### Features\n\n- Starts twice as fast.\n"
    );
    assert!(!dir.path().join(".changes/starts-twice-as-fast.md").exists());
    assert_eq!(git(dir.path(), &["tag", "--points-at", "HEAD"]), "v0.3.1\n");
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
}

#[test]
fn publishes_only_what_the_registry_lacks_and_creates_the_hosting_release() {
    let dir = fixed();
    let _ = release(dir.path(), &["add", "b=patch", "-m", "Fix"], &[]);
    commit(dir.path(), "fix: b");
    let output = release(dir.path(), &[], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let _ = git(
        dir.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/acme/shop.git",
        ],
    );
    let server = Server::start(vec![
        (
            "/@acme%2fa".to_owned(),
            br#"{ "versions": { "0.3.1": {} } }"#.to_vec(),
        ),
        ("/repos/acme/shop/releases".to_owned(), b"{}".to_vec()),
    ]);
    write(
        dir.path(),
        &[(".npmrc", &format!("@acme:registry={}/\n", server.url))],
    );
    let env = [("GITHUB_API_URL", server.url.as_str())];

    let output = release(dir.path(), &["publish", "--dry-run"], &env);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Skipped @acme/a@0.3.1: the registry already has it\nSkipped b@0.3.1: it's private\nWould create the GitHub release v0.3.1\n\nNothing was published, because of --dry-run.\n"
    );
    assert_eq!(server.hits("/repos/acme/shop/releases"), 0);

    let output = release(dir.path(), &["publish"], &env);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("creating the GitHub release v0.3.1 needs GITHUB_TOKEN"),
        "{}",
        stderr(&output)
    );

    let mut with_token = env.to_vec();
    with_token.push(("GITHUB_TOKEN", "secret"));
    let output = release(dir.path(), &["publish"], &with_token);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).ends_with("Created the GitHub release v0.3.1\n"),
        "{}",
        stdout(&output)
    );
    assert_eq!(server.hits("/repos/acme/shop/releases"), 1);
}

#[test]
fn plans_one_version_for_every_package_of_axle_itself() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = axle!(&root, &["release", "--dry-run"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let shown = stdout(&output);
    if shown.starts_with("Nothing to release") {
        return;
    }
    let section = |heading: &str| -> Vec<String> {
        shown
            .split("\n\n")
            .find_map(|part| part.strip_prefix(&format!("{heading}\n")))
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .map(str::to_owned)
            .collect()
    };
    let rest = section("Outside any group");
    let targets: Vec<&str> = rest
        .iter()
        .filter_map(|line| line.rsplit_once(" to ").map(|(_, to)| to))
        .collect();
    assert!(targets.len() > 10, "{shown}");
    assert!(targets.iter().all(|to| *to == targets[0]), "{shown}");
    assert!(
        rest.iter().any(|line| line.starts_with("@axle-rs/axle ")),
        "{shown}"
    );
    assert!(
        !rest.iter().any(|line| line.starts_with("axle ")),
        "{shown}"
    );
    assert!(shown.contains("Cargo.toml"), "{shown}");
    let editors = section("editors");
    assert!(
        editors.is_empty() || editors.iter().all(|line| line.starts_with("axle ")),
        "{shown}"
    );
    assert_eq!(
        shown.contains("editors/jetbrains/gradle.properties"),
        !editors.is_empty(),
        "{shown}"
    );
}

fn published(dir: &Path) -> String {
    let server = Server::start(Vec::new());
    let output = release(
        dir,
        &["publish", "--dry-run"],
        &[("npm_config_registry", &server.url)],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    stdout(&output)
}

#[test]
fn releases_pre_releases_then_graduates_them() {
    let dir = shop();
    let output = release(dir.path(), &["--pre", "beta", "--dry-run"], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let shown = stdout(&output);
    for expected in [
        "ui   1.0.0 to 1.1.0-beta.0",
        "web  2.1.0 to 2.1.1-beta.0",
        "## 1.1.0-beta.0 (2026-12-05)",
    ] {
        assert!(shown.contains(expected), "{expected}\n{shown}");
    }

    let output = release(dir.path(), &["--pre", "beta"], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        git(dir.path(), &["tag", "--points-at", "HEAD"]),
        "ui@1.1.0-beta.0\nweb@2.1.1-beta.0\n"
    );
    assert!(
        read(dir.path(), "packages/web/package.json").contains("\"ui\": \"^1.1.0-beta.0\""),
        "{}",
        read(dir.path(), "packages/web/package.json")
    );

    assert_eq!(
        published(dir.path()),
        "Would publish ui@1.1.0-beta.0 with npm publish --tag beta\nWould publish web@2.1.1-beta.0 with npm publish --tag beta\n\nNothing was published, because of --dry-run.\n"
    );
    write(
        dir.path(),
        &[(
            "package.json",
            r#"{ "name": "shop", "private": true, "workspaces": ["packages/*"], "packageManager": "bun@1.3.0" }"#,
        )],
    );
    let shown = published(dir.path());
    assert!(
        shown.contains("Would publish ui@1.1.0-beta.0 with bun publish --tag beta"),
        "{shown}"
    );
    let _ = git(dir.path(), &["checkout", "--", "package.json"]);

    write(
        dir.path(),
        &[("packages/ui/src/price.ts", "export const price = 1\n")],
    );
    commit(dir.path(), "fix(ui): round prices");
    let output = release(dir.path(), &[], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        git(dir.path(), &["tag", "--points-at", "HEAD"]),
        "ui@1.1.0-beta.1\nweb@2.1.1-beta.1\n"
    );

    let output = release(dir.path(), &["--pre", "alpha"], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).starts_with("Nothing to release"),
        "{}",
        stdout(&output)
    );

    let output = release(dir.path(), &["--graduate"], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        git(dir.path(), &["tag", "--points-at", "HEAD"]),
        "ui@1.1.0\nweb@2.1.1\n"
    );
    let changelog = read(dir.path(), "packages/ui/CHANGELOG.md");
    assert!(
        changelog.starts_with(
            "# Changelog\n\n## 1.1.0 (2026-12-05)\n\n### Features\n\n- buttons take an icon\n\n### Fixes\n\n- round prices\n\n## 1.1.0-beta.1 (2026-12-05)\n"
        ),
        "{changelog}"
    );
    assert!(
        read(dir.path(), "packages/web/package.json").contains("\"ui\": \"^1.1.0\""),
        "{}",
        read(dir.path(), "packages/web/package.json")
    );
    let output = release(dir.path(), &["--graduate"], &[]);
    assert!(
        stdout(&output).starts_with("Nothing to release"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn refuses_a_pre_release_name_npm_cant_use() {
    let dir = shop();
    for (arguments, expected) in [
        (&["--pre", "1"][..], "'1' isn't a value for --pre"),
        (&["--pre", "latest"][..], "'latest' isn't a value for --pre"),
        (&["--pre", "beta", "--graduate"][..], "cannot be used with"),
    ] {
        let output = release(dir.path(), arguments, &[]);
        assert_eq!(output.status.code(), Some(1), "{arguments:?}");
        assert!(stderr(&output).contains(expected), "{}", stderr(&output));
    }
}

const GROUPS: &str = r#"[release]
mode = "independent"

[[release.groups]]
name = "sdk"
packages = ["@acme/sdk-*"]
mode = "fixed"
alsoUpdate = ["sdk.properties"]

[[release.groups]]
name = "tools"
packages = ["cli"]
tag = "{name}-v{version}"
changelog = false
"#;

fn grouped(settings: &str) -> TempDir {
    let dir = git_repo(&[
        ("package.json", ROOT),
        (".gitignore", ".gitconfig-for-tests\n"),
        ("axle.toml", settings),
        ("sdk.properties", "version=3.0.0\n"),
        (
            "packages/sdk-node/package.json",
            r#"{ "name": "@acme/sdk-node", "version": "3.0.0" }"#,
        ),
        (
            "packages/sdk-web/package.json",
            r#"{ "name": "@acme/sdk-web", "version": "3.0.0", "dependencies": { "util": "^1.0.0" } }"#,
        ),
        (
            "packages/util/package.json",
            r#"{ "name": "util", "version": "1.0.0" }"#,
        ),
        (
            "packages/cli/package.json",
            r#"{ "name": "cli", "version": "0.4.0" }"#,
        ),
    ]);
    for tag in ["sdk@3.0.0", "util@1.0.0", "cli-v0.4.0"] {
        let _ = git(dir.path(), &["tag", tag]);
    }
    write(
        dir.path(),
        &[("packages/sdk-node/stream.js", "export {}\n")],
    );
    commit(dir.path(), "feat(sdk): streaming");
    write(dir.path(), &[("packages/cli/main.js", "export {}\n")]);
    commit(dir.path(), "fix(cli): exit code");
    dir
}

#[test]
fn releases_each_group_with_its_own_settings() {
    let dir = grouped(GROUPS);
    let output = release(dir.path(), &["--dry-run"], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let shown = stdout(&output);
    assert!(
        shown.starts_with(
            "sdk\n  @acme/sdk-node  3.0.0 to 3.1.0\n  @acme/sdk-web   3.0.0 to 3.1.0\n\ntools\n  cli  0.4.0 to 0.4.1\n\n"
        ),
        "{shown}"
    );

    let output = release(dir.path(), &[], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        git(dir.path(), &["log", "-1", "--format=%s"]).trim(),
        "chore(release): sdk@3.1.0, cli-v0.4.1"
    );
    for package in ["sdk-node", "sdk-web"] {
        assert_eq!(
            read(dir.path(), &format!("packages/{package}/CHANGELOG.md")),
            "# Changelog\n\n## 3.1.0 (2026-12-05)\n\n### Features\n\n- streaming\n"
        );
    }
    assert!(!dir.path().join("packages/cli/CHANGELOG.md").exists());
    assert_eq!(read(dir.path(), "sdk.properties"), "version=3.1.0\n");

    assert_eq!(
        published(dir.path()),
        "Would publish cli@0.4.1 with npm publish\nWould publish @acme/sdk-node@3.1.0 with npm publish\nWould publish @acme/sdk-web@3.1.0 with npm publish\n\nNothing was published, because of --dry-run.\n"
    );

    write(dir.path(), &[("packages/util/sum.js", "export {}\n")]);
    commit(dir.path(), "fix(util): sums");
    let output = release(dir.path(), &["--group", "sdk", "--dry-run"], &[]);
    assert!(
        stdout(&output).starts_with("Nothing to release"),
        "{}",
        stdout(&output)
    );
    let output = release(dir.path(), &["--dry-run"], &[]);
    let shown = stdout(&output);
    assert!(
        shown.starts_with(
            "sdk\n  @acme/sdk-node  3.1.0 to 3.1.1\n  @acme/sdk-web   3.1.0 to 3.1.1\n\nOutside any group\n  util  1.0.0 to 1.0.1\n\n"
        ),
        "{shown}"
    );

    let output = release(dir.path(), &["--group", "web"], &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("'web' isn't a value for --group")
            && stderr(&output).contains("Use one of the release groups in axle.toml: sdk, tools."),
        "{}",
        stderr(&output)
    );
}

#[test]
fn releases_one_group_from_change_files_and_keeps_the_rest_of_each_file() {
    let dir = grouped(&GROUPS.replace(
        "mode = \"independent\"",
        "mode = \"independent\"\nversions = \"changes\"",
    ));
    let output = release(
        dir.path(),
        &[
            "add",
            "@acme/sdk-web=minor",
            "util=patch",
            "-m",
            "Sums in the SDK.",
        ],
        &[],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    commit(dir.path(), "feat: sums in the sdk");

    let output = release(dir.path(), &["--group", "sdk"], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        git(dir.path(), &["tag", "--points-at", "HEAD"]),
        "sdk@3.1.0\n"
    );
    assert_eq!(
        read(dir.path(), ".changes/sums-in-the-sdk.md"),
        "---\n\"util\": patch\n---\n\nSums in the SDK.\n"
    );
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");

    let output = release(dir.path(), &[], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        git(dir.path(), &["tag", "--points-at", "HEAD"]),
        "sdk@3.1.1\nutil@1.0.1\n"
    );
    assert!(!dir.path().join(".changes/sums-in-the-sdk.md").exists());

    write(
        dir.path(),
        &[(
            "axle.toml",
            &format!("{GROUPS}versions = \"commits\"\n").replace(
                "mode = \"independent\"",
                "mode = \"independent\"\nversions = \"changes\"",
            ),
        )],
    );
    let output = release(dir.path(), &["add", "cli=patch", "-m", "Exit codes."], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    commit(dir.path(), "fix: exit codes");
    let output = release(dir.path(), &["--dry-run"], &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output)
            .contains(".changes/exit-codes.md names cli, whose versions come from commits"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn leaves_the_commits_of_grouped_packages_out_of_a_fixed_repository() {
    let dir = grouped(
        "[release]\nmode = \"fixed\"\n\n[[release.groups]]\nname = \"sdk\"\npackages = [\"@acme/sdk-*\"]\nmode = \"independent\"\n",
    );
    let _ = git(dir.path(), &["tag", "v1.0.0", "HEAD~2"]);
    let output = release(dir.path(), &[], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).starts_with(
            "sdk\n  @acme/sdk-node  3.0.0 to 3.1.0\n  @acme/sdk-web   3.0.0 to 3.0.1\n\nOutside any group\n  cli   0.4.0 to 1.0.1\n  util  1.0.0 to 1.0.1\n"
        ),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        git(dir.path(), &["tag", "--points-at", "HEAD"]),
        "@acme/sdk-node@3.1.0\n@acme/sdk-web@3.0.1\nv1.0.1\n"
    );
    assert_eq!(
        read(dir.path(), "CHANGELOG.md"),
        "# Changelog\n\n## 1.0.1 (2026-12-05)\n\n### Fixes\n\n- exit code\n"
    );
    assert!(
        read(dir.path(), "packages/sdk-web/CHANGELOG.md").contains("- Updated dependencies"),
        "{}",
        read(dir.path(), "packages/sdk-web/CHANGELOG.md")
    );
}

#[test]
fn refuses_release_groups_that_overlap_or_clash() {
    let dir = shop();
    for (settings, expected) in [
        (
            "[[release.groups]]\nname = \"a\"\npackages = [\"ui\", \"web\"]\n\n[[release.groups]]\nname = \"b\"\npackages = [\"w*\"]\n",
            "web is in the release groups a and b",
        ),
        (
            "[[release.groups]]\nname = \"a\"\npackages = [\"uii\"]\n",
            "uii, in the release group a, matches no package with a version",
        ),
        (
            "[release]\nmode = \"fixed\"\n\n[[release.groups]]\nname = \"a\"\npackages = [\"ui\"]\nmode = \"fixed\"\ntag = \"v{version}\"\n",
            "the repository and the release group a would both be tagged v1.0.0",
        ),
        (
            "[[release.groups]]\nname = \"ui\"\npackages = [\"web\"]\nmode = \"fixed\"\n",
            "ui and the release group ui would both be tagged ui@1.0.0",
        ),
        (
            "[release]\ntag = \"release-{name}\"\n",
            "the tag format release-{name} has no {version}",
        ),
        (
            "[[release.groups]]\nname = \"a\"\npackages = [\"ui\"]\n\n[[release.groups]]\nname = \"a\"\npackages = [\"web\"]\n",
            "more than one release group is named 'a'",
        ),
    ] {
        write(dir.path(), &[("axle.toml", settings)]);
        let output = release(dir.path(), &["--dry-run"], &[]);
        assert_eq!(output.status.code(), Some(1), "{settings}");
        assert!(
            stderr(&output).contains(expected),
            "{settings}\n{}",
            stderr(&output)
        );
    }
}
