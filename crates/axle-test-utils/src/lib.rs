use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

mod azure;
mod collector;
mod http;
#[cfg(unix)]
mod locked;
mod s3;
mod server;
mod terminal;

pub use azure::{AzureAccess, FakeAzure};
pub use collector::{FakeCollector, Received};
#[cfg(unix)]
pub use locked::Locked;
pub use s3::FakeS3;
pub use server::{Server, Silent, tarball};
pub use tempfile::TempDir;
pub use terminal::{Finished, Terminal};

const SETTINGS: [&str; 95] = [
    "NO_COLOR",
    "CLICOLOR",
    "CLICOLOR_FORCE",
    "CI",
    "AXLE_ROOT",
    "AXLE_TASKS",
    "AXLE_SCM_BASE",
    "AXLE_SCM_HEAD",
    "GITHUB_BASE_REF",
    "CI_MERGE_REQUEST_TARGET_BRANCH_NAME",
    "BITBUCKET_PR_DESTINATION_BRANCH",
    "SYSTEM_PULLREQUEST_TARGETBRANCH",
    "BUILDKITE_PULL_REQUEST_BASE_BRANCH",
    "AXLE_CACHE_DIR",
    "AXLE_ENV_MODE",
    "AXLE_CONCURRENCY",
    "AXLE_SHARD",
    "AXLE_CONTINUE",
    "AXLE_LOG_ORDER",
    "AXLE_OUTPUT_LOGS",
    "AXLE_CACHE_MAX_AGE",
    "AXLE_CACHE_MAX_SIZE",
    "AXLE_CHECK_INPUTS",
    "AXLE_CHECK_INPUTS_WITH",
    "AXLE_UI",
    "AXLE_REMOTE_CACHE_URL",
    "AXLE_REMOTE_CACHE_TEAM",
    "AXLE_REMOTE_CACHE_TOKEN",
    "AXLE_REMOTE_CACHE_SIGNATURE_KEY",
    "AXLE_REMOTE_CACHE_ENCRYPTION_KEY",
    "AXLE_REMOTE_CACHE_TIMEOUT",
    "AXLE_REMOTE_CACHE_REPORTS",
    "AXLE_REMOTE_CACHE_LOGS",
    "AXLE_REMOTE_CACHE_ID_TOKEN",
    "ACTIONS_ID_TOKEN_REQUEST_URL",
    "ACTIONS_ID_TOKEN_REQUEST_TOKEN",
    "AXLE_REPOSITORY",
    "GITHUB_REPOSITORY",
    "GITHUB_SERVER_URL",
    "CI_PROJECT_URL",
    "BITBUCKET_GIT_HTTP_ORIGIN",
    "GITHUB_HEAD_REF",
    "GITHUB_REF_NAME",
    "GITHUB_REF",
    "GITHUB_SHA",
    "CI_PROJECT_PATH",
    "CI_MERGE_REQUEST_SOURCE_BRANCH_NAME",
    "CI_COMMIT_BRANCH",
    "CI_COMMIT_SHA",
    "CI_MERGE_REQUEST_IID",
    "BITBUCKET_REPO_FULL_NAME",
    "BITBUCKET_BRANCH",
    "BITBUCKET_COMMIT",
    "BITBUCKET_PR_ID",
    "BUILD_REPOSITORY_URI",
    "BUILD_SOURCEBRANCH",
    "BUILD_SOURCEVERSION",
    "SYSTEM_PULLREQUEST_SOURCEBRANCH",
    "SYSTEM_PULLREQUEST_PULLREQUESTID",
    "GITHUB_RUN_ID",
    "GITHUB_RUN_ATTEMPT",
    "CI_PIPELINE_ID",
    "CI_PIPELINE_URL",
    "BITBUCKET_PIPELINE_UUID",
    "BUILD_BUILDID",
    "SYSTEM_COLLECTIONURI",
    "SYSTEM_TEAMPROJECT",
    "BUILDKITE_BUILD_ID",
    "BUILDKITE_BUILD_URL",
    "CIRCLE_WORKFLOW_ID",
    "CIRCLE_BUILD_URL",
    "AXLE_CONFIG_DIR",
    "AZURE_STORAGE_ENDPOINT",
    "AZURE_STORAGE_KEY",
    "AZURE_STORAGE_SAS_TOKEN",
    "AWS_ENDPOINT_URL",
    "AWS_ENDPOINT_URL_S3",
    "AWS_REGION",
    "AWS_DEFAULT_REGION",
    "AWS_ACCESS_KEY_ID",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "npm_config_registry",
    "OTEL_SDK_DISABLED",
    "OTEL_TRACES_EXPORTER",
    "OTEL_EXPORTER_OTLP_ENDPOINT",
    "OTEL_EXPORTER_OTLP_TRACES_ENDPOINT",
    "OTEL_EXPORTER_OTLP_HEADERS",
    "OTEL_EXPORTER_OTLP_TRACES_HEADERS",
    "OTEL_EXPORTER_OTLP_PROTOCOL",
    "OTEL_EXPORTER_OTLP_TRACES_PROTOCOL",
    "OTEL_EXPORTER_OTLP_TIMEOUT",
    "OTEL_EXPORTER_OTLP_TRACES_TIMEOUT",
    "OTEL_SERVICE_NAME",
    "OTEL_RESOURCE_ATTRIBUTES",
];

#[must_use]
pub fn axle_command(binary: &str, folder: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(binary);
    for name in SETTINGS {
        command.env_remove(name);
    }
    command
        .env("AXLE_CACHE", "none")
        .args(args)
        .current_dir(folder);
    command
}

#[must_use]
pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[must_use]
pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[must_use]
pub fn repo(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().expect("a temporary folder");
    write(dir.path(), files);
    dir
}

pub fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, contents) in files {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().expect("the file has a folder"))
            .expect("the folder is created");
        fs::write(path, contents).expect("the file is written");
    }
}

#[must_use]
pub fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap_or_else(|error| panic!("{file} is read: {error}"))
}

pub fn copy(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).expect("the folder is readable") {
        let entry = entry.expect("an entry");
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            fs::create_dir_all(&target).expect("a folder");
            copy(&entry.path(), &target);
        } else {
            fs::write(target, fs::read(entry.path()).expect("a readable file")).expect("a copy");
        }
    }
}

#[must_use]
pub fn package(name: &str) -> String {
    format!(r#"{{ "name": "{name}" }}"#)
}

#[must_use]
pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Axle",
            "-c",
            "user.email=axle@example.com",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[must_use]
pub fn git_repo(files: &[(&str, &str)]) -> TempDir {
    let dir = repo(files);
    let _ = git(dir.path(), &["init", "--quiet"]);
    commit(dir.path(), "start");
    dir
}

#[must_use]
pub fn git_fixture(name: &str) -> TempDir {
    let dir = repo(&[]);
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures")
            .join(name),
        dir.path(),
    );
    let _ = git(dir.path(), &["init", "--quiet"]);
    commit(dir.path(), "start");
    dir
}

#[must_use]
pub fn git_identity(dir: &Path) -> Vec<(String, String)> {
    let empty = dir.join(".gitconfig-for-tests");
    fs::write(&empty, "").expect("the file");
    vec![
        ("GIT_AUTHOR_NAME".to_owned(), "Axle".to_owned()),
        ("GIT_AUTHOR_EMAIL".to_owned(), "axle@example.com".to_owned()),
        ("GIT_COMMITTER_NAME".to_owned(), "Axle".to_owned()),
        (
            "GIT_COMMITTER_EMAIL".to_owned(),
            "axle@example.com".to_owned(),
        ),
        ("GIT_CONFIG_GLOBAL".to_owned(), empty.display().to_string()),
        ("GIT_CONFIG_NOSYSTEM".to_owned(), "1".to_owned()),
    ]
}

pub fn commit(dir: &Path, message: &str) {
    let _ = git(dir, &["add", "--all"]);
    let _ = git(dir, &["commit", "--quiet", "--allow-empty", "-m", message]);
}

#[must_use]
pub fn borrowed(files: &[(String, String)]) -> Vec<(&str, &str)> {
    files
        .iter()
        .map(|(path, contents)| (path.as_str(), contents.as_str()))
        .collect()
}

pub fn fastest(runs: usize, mut measure: impl FnMut() -> Duration) -> Duration {
    (0..runs)
        .map(|_| measure())
        .min()
        .expect("at least one run")
}

#[must_use]
pub fn plugin(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/plugins")
        .join(name)
}

#[must_use]
pub fn official_plugin(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the repository's root")
        .join("plugins")
        .join(name)
}

#[must_use]
pub fn installed(program: &str) -> bool {
    if which::which(program).is_ok() {
        return true;
    }
    assert!(
        std::env::var_os("AXLE_TEST_TOOLCHAINS").is_none(),
        "{program} isn't installed, and AXLE_TEST_TOOLCHAINS is set, so it has to be"
    );
    eprintln!("skipped: {program} isn't installed");
    false
}

#[must_use]
pub fn plugin_starts(root: &Path) -> usize {
    fs::read_to_string(root.join(".axle/plugin-starts")).map_or(0, |text| text.lines().count())
}

#[must_use]
pub fn events(output: &str) -> Vec<serde_json::Value> {
    output
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line is JSON"))
        .collect()
}

#[must_use]
pub fn named<'a>(events: &'a [serde_json::Value], name: &str) -> Vec<&'a serde_json::Value> {
    events
        .iter()
        .filter(|event| event["event"] == name)
        .collect()
}

#[must_use]
pub fn statuses(output: &Output) -> Vec<(String, String)> {
    let events = events(&stdout(output));
    named(&events, "task-finished")
        .into_iter()
        .map(|event| {
            let text = |key: &str| event[key].as_str().unwrap_or_default().to_owned();
            (text("task"), text("status"))
        })
        .collect()
}

#[must_use]
pub fn printed(output: &Output) -> Vec<String> {
    let events = events(&stdout(output));
    named(&events, "output")
        .into_iter()
        .filter_map(|event| event["line"].as_str())
        .filter(|line| line.starts_with("printed"))
        .map(ToOwned::to_owned)
        .collect()
}

#[macro_export]
macro_rules! axle {
    ($folder:expr, $args:expr $(,)?) => {
        $crate::axle!($folder, $args, &[])
    };
    ($folder:expr, $args:expr, $env:expr $(,)?) => {
        $crate::output(
            $crate::axle_command(env!("CARGO_BIN_EXE_axle"), $folder, $args),
            $env,
        )
    };
}

#[must_use]
pub fn output(mut command: Command, env: &[(&str, &str)]) -> Output {
    command
        .envs(env.iter().copied())
        .output()
        .expect("the axle binary runs")
}
