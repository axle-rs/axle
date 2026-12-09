use std::ffi::OsStr;
use std::io::Write;
use std::process::{Command, Output, Stdio};

use axle_test_utils::{TempDir, axle_command, events, git_repo, named, repo, stderr, stdout};
use serde_json::Value;

const BUILD: &str = r#"const fs = require("fs");
fs.mkdirSync("dist", { recursive: true });
fs.writeFileSync("dist/out.txt", "built " + require("./package.json").name);
console.log("built " + require("./package.json").name);
"#;

const SECRET: &str = "a team secret that is long enough";

fn checkout() -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "dist/\nnode_modules/\n"),
        (
            "packages/core/package.json",
            r#"{ "name": "core", "scripts": { "build": "node build.js" } }"#,
        ),
        ("packages/core/build.js", BUILD),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "node build.js" }, "dependencies": { "core": "*" } }"#,
        ),
        ("packages/web/build.js", BUILD),
    ])
}

struct Machine {
    checkout: TempDir,
    cache: TempDir,
    config: TempDir,
}

impl Machine {
    fn new() -> Self {
        Self {
            checkout: checkout(),
            cache: repo(&[]),
            config: repo(&[]),
        }
    }

    fn command(&self, remote: impl AsRef<OsStr>, args: &[&str]) -> Command {
        let mut command = axle_command(env!("CARGO_BIN_EXE_axle"), self.checkout.path(), args);
        command
            .env("AXLE_CACHE", "local:rw")
            .env("AXLE_CACHE_DIR", self.cache.path())
            .env("AXLE_CONFIG_DIR", self.config.path())
            .env("AXLE_REMOTE_CACHE_URL", remote);
        command
    }

    fn json(command: &mut Command) -> Vec<Value> {
        let output: Output = command.output().expect("the axle binary runs");
        assert!(output.status.success(), "{}", stderr(&output));
        events(&stdout(&output))
    }

    fn run(&self, remote: impl AsRef<OsStr>, extra: &[(&str, &str)]) -> Vec<Value> {
        let mut command = self.command(remote, &["run", "build", "--json"]);
        command.envs(extra.iter().copied());
        Self::json(&mut command)
    }
}

#[test]
fn a_second_machine_gets_every_task_from_the_remote_cache() {
    let remote = repo(&[]);
    let ci = Machine::new();
    let first = ci.run(remote.path(), &[]);
    let stored = named(&first, "cache-stored");
    assert_eq!(stored.len(), 2, "{first:?}");
    assert!(stored.iter().all(|event| event["remote"] == true));
    assert_eq!(named(&first, "cache-hit"), Vec::<&Value>::new());

    let laptop = Machine::new();
    let second = laptop.run(remote.path(), &[]);
    let hits = named(&second, "cache-hit");
    assert_eq!(hits.len(), 2, "{second:?}");
    assert!(hits.iter().all(|event| event["source"] == "remote"));
    let built = std::fs::read_to_string(laptop.checkout.path().join("packages/web/dist/out.txt"))
        .expect("the output is restored");
    assert_eq!(built, "built web");

    let third = laptop.run(remote.path(), &[]);
    let hits = named(&third, "cache-hit");
    assert_eq!(hits.len(), 2, "{third:?}");
    assert!(hits.iter().all(|event| event["source"] == "local"));
}

#[test]
fn remote_read_only_never_uploads() {
    let remote = repo(&[]);
    let laptop = Machine::new();
    let events = laptop.run(remote.path(), &[("AXLE_CACHE", "local:rw,remote:r")]);
    let stored = named(&events, "cache-stored");
    assert_eq!(stored.len(), 2, "{events:?}");
    assert!(stored.iter().all(|event| event["remote"] == false));
    assert_eq!(
        std::fs::read_dir(remote.path())
            .expect("the remote folder exists")
            .count(),
        0
    );
}

#[test]
fn an_unreachable_remote_warns_once_and_the_run_passes() {
    let remote = repo(&[]);
    let missing = remote.path().join("missing");
    let machine = Machine::new();
    let events = machine.run(&missing, &[]);
    let warnings: Vec<&Value> = named(&events, "warning")
        .into_iter()
        .filter(|event| event["code"] == "remote-cache-unreachable")
        .collect();
    assert_eq!(warnings.len(), 1, "{events:?}");
    assert_eq!(named(&events, "task-finished").len(), 2);
}

#[test]
fn an_entry_that_unpacks_past_the_cache_size_is_a_miss() {
    let remote = repo(&[]);
    Machine::new().run(remote.path(), &[]);
    let laptop = Machine::new();
    let events = laptop.run(remote.path(), &[("AXLE_CACHE_MAX_SIZE", "2KB")]);
    let warnings = named(&events, "warning");
    assert_eq!(warnings.len(), 2, "{events:?}");
    assert!(
        warnings
            .iter()
            .all(|warning| warning["code"] == "cache-entry-too-large")
    );
    assert_eq!(named(&events, "cache-hit"), Vec::<&Value>::new());
    assert_eq!(named(&events, "task-finished").len(), 2);
}

#[test]
fn a_remote_that_never_answers_times_out_and_the_run_passes() {
    let silent = axle_test_utils::Silent::start();
    let machine = Machine::new();
    let started = std::time::Instant::now();
    let events = machine.run(&silent.url, &[("AXLE_REMOTE_CACHE_TIMEOUT", "1s")]);
    let warnings = named(&events, "warning");
    assert_eq!(warnings.len(), 1, "{events:?}");
    assert_eq!(warnings[0]["code"], "remote-cache-unreachable");
    assert!(
        warnings[0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("gave no answer for 1s")),
        "{events:?}"
    );
    assert_eq!(named(&events, "task-finished").len(), 2);
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
    let output = machine
        .command(&silent.url, &["run", "build"])
        .env("AXLE_REMOTE_CACHE_TIMEOUT", "soon")
        .output()
        .expect("the axle binary runs");
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("AXLE_REMOTE_CACHE_TIMEOUT"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn signed_and_encrypted_entries_need_the_same_keys() {
    let remote = repo(&[]);
    let keys = [
        ("AXLE_REMOTE_CACHE_SIGNATURE_KEY", SECRET),
        ("AXLE_REMOTE_CACHE_ENCRYPTION_KEY", SECRET),
    ];
    let toml = "[cache.remote]\nsignature = true\nencryption = true\n";
    let ci = Machine::new();
    std::fs::write(ci.checkout.path().join("axle.toml"), toml).expect("written");
    ci.run(remote.path(), &keys);

    let stranger = Machine::new();
    std::fs::write(stranger.checkout.path().join("axle.toml"), toml).expect("written");
    let other = [
        (
            "AXLE_REMOTE_CACHE_SIGNATURE_KEY",
            "a different secret, also long enough",
        ),
        ("AXLE_REMOTE_CACHE_ENCRYPTION_KEY", SECRET),
        ("AXLE_CACHE", "local:rw,remote:r"),
    ];
    let refused = stranger.run(remote.path(), &other);
    assert!(named(&refused, "cache-hit").is_empty(), "{refused:?}");
    assert!(
        named(&refused, "warning")
            .iter()
            .any(|event| event["code"] == "remote-cache-entry-refused"),
        "{refused:?}"
    );

    let teammate = Machine::new();
    std::fs::write(teammate.checkout.path().join("axle.toml"), toml).expect("written");
    let hits = teammate.run(remote.path(), &keys);
    assert_eq!(named(&hits, "cache-hit").len(), 2, "{hits:?}");
}

#[test]
fn a_missing_key_is_an_error() {
    let remote = repo(&[]);
    let machine = Machine::new();
    std::fs::write(
        machine.checkout.path().join("axle.toml"),
        "[cache.remote]\nsignature = true\n",
    )
    .expect("written");
    let output = machine
        .command(remote.path(), &["run", "build"])
        .output()
        .expect("the axle binary runs");
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("AXLE_REMOTE_CACHE_SIGNATURE_KEY isn't set"),
        "{}",
        stderr(&output)
    );
}

const WRITER: &str = "ci-token-0123456789";
const READER: &str = "dev-token-0123456789";

fn server() -> (TempDir, axle_server::Running) {
    let storage = repo(&[]);
    let variables = [
        ("AXLE_SERVER_ADDRESS", "127.0.0.1:0".to_owned()),
        ("AXLE_SERVER_STORAGE", storage.path().display().to_string()),
        (
            "AXLE_SERVER_TOKENS",
            format!("ci:rw:{WRITER},dev:r:{READER}"),
        ),
    ];
    let config = axle_server::Config::from_env(|name| {
        variables
            .iter()
            .find(|(found, _)| *found == name)
            .map(|(_, value)| value.clone())
    })
    .expect("a valid config");
    let running = axle_server::spawn(config).expect("the server starts");
    (storage, running)
}

impl Machine {
    fn login(&self, url: &str, token: &str) -> Output {
        Self::typed(&mut self.command(url, &["login", url]), token)
    }

    fn typed(command: &mut Command, token: &str) -> Output {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the axle binary runs");
        child
            .stdin
            .take()
            .expect("stdin is piped")
            .write_all(format!("{token}\n").as_bytes())
            .expect("the token is written");
        child.wait_with_output().expect("axle login finishes")
    }
}

#[test]
fn ci_writes_to_a_server_and_a_laptop_logged_in_reads_from_it() {
    let (_storage, running) = server();
    let url = running.url();
    let ci = Machine::new();
    let first = ci.run(&url, &[("AXLE_REMOTE_CACHE_TOKEN", WRITER)]);
    assert_eq!(named(&first, "cache-stored").len(), 2, "{first:?}");
    assert!(named(&first, "warning").is_empty(), "{first:?}");

    let laptop = Machine::new();
    let output = laptop.login(&url, READER);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("may read from the cache"),
        "{}",
        stdout(&output)
    );
    let second = laptop.run(&url, &[("AXLE_CACHE", "local:rw,remote:r")]);
    let hits = named(&second, "cache-hit");
    assert_eq!(hits.len(), 2, "{second:?}");
    assert!(hits.iter().all(|event| event["source"] == "remote"));

    let output = laptop
        .command(&url, &["logout"])
        .output()
        .expect("the axle binary runs");
    assert!(
        stdout(&output).contains("Logged out of"),
        "{}",
        stdout(&output)
    );
    let saved = std::fs::read_to_string(laptop.config.path().join("tokens.json"))
        .expect("the tokens file is kept");
    assert!(!saved.contains(READER), "{saved}");
}

#[test]
fn login_reads_the_address_from_axle_toml_and_warns_about_it_once() {
    let (_storage, running) = server();
    let machine = Machine::new();
    std::fs::write(
        machine.checkout.path().join("axle.toml"),
        format!(
            "projects = [\"services/*\"]

[cache.remote]
url = \"{}\"
",
            running.url()
        ),
    )
    .expect("axle.toml is written");
    let mut command = machine.command("", &["login"]);
    command.env_remove("AXLE_REMOTE_CACHE_URL");
    let output = Machine::typed(&mut command, READER);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stderr(&output).matches("doesn't match any folder").count(),
        1,
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_read_only_token_still_reads_and_warns_once_about_uploads() {
    let (_storage, running) = server();
    let url = running.url();
    let ci = Machine::new();
    ci.run(&url, &[("AXLE_REMOTE_CACHE_TOKEN", WRITER)]);

    let laptop = Machine::new();
    std::fs::write(
        laptop.checkout.path().join("packages/web/build.js"),
        format!("{BUILD}// changed\n"),
    )
    .expect("the build script is changed");
    let events = laptop.run(&url, &[("AXLE_REMOTE_CACHE_TOKEN", READER)]);
    let hits = named(&events, "cache-hit");
    assert_eq!(hits.len(), 1, "{events:?}");
    assert_eq!(hits[0]["task"], "core#build");
    assert_eq!(hits[0]["source"], "remote");
    let warnings = named(&events, "warning");
    assert_eq!(warnings.len(), 1, "{events:?}");
    assert_eq!(warnings[0]["code"], "remote-cache-read-only");
}

#[test]
fn a_wrong_token_is_refused_at_login_and_warns_once_in_a_run() {
    let (_storage, running) = server();
    let url = running.url();
    let machine = Machine::new();
    let output = machine.login(&url, "not-a-known-token-at-all");
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("refused the token"),
        "{}",
        stderr(&output)
    );
    assert!(!machine.config.path().join("tokens.json").exists());
    let events = machine.run(
        &url,
        &[("AXLE_REMOTE_CACHE_TOKEN", "not-a-known-token-at-all")],
    );
    let warnings = named(&events, "warning");
    assert_eq!(warnings.len(), 1, "{events:?}");
    assert_eq!(warnings[0]["code"], "remote-cache-unreachable");
}

#[test]
fn unlink_removes_the_remote_cache_from_axle_toml() {
    let machine = Machine::new();
    let config = machine.checkout.path().join("axle.toml");
    std::fs::write(
        &config,
        "# Settings\n[cache]\ndir = \".cache\"\n\n[cache.remote]\nurl = \"https://cache.example.com\"\nsignature = true\n\n[run]\nconcurrency = 2\n",
    )
    .expect("axle.toml is written");
    let unlink = || {
        machine
            .command("", &["unlink"])
            .env_remove("AXLE_REMOTE_CACHE_URL")
            .output()
            .expect("the axle binary runs")
    };
    let output = unlink();
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains(
            "Unlinked this repository from the remote cache at https://cache.example.com"
        ),
        "{}",
        stdout(&output)
    );
    assert_eq!(
        std::fs::read_to_string(&config).expect("axle.toml"),
        "# Settings\n[cache]\ndir = \".cache\"\n\n[run]\nconcurrency = 2\n"
    );
    let output = unlink();
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("isn't linked to a remote cache"),
        "{}",
        stdout(&output)
    );
    std::fs::write(&config, "[cache.remote]\nurl = \"s3://bucket\"\n").expect("axle.toml");
    assert!(unlink().status.success());
    assert_eq!(std::fs::read_to_string(&config).expect("axle.toml"), "");
}

#[test]
fn link_writes_the_remote_cache_into_axle_toml() {
    let machine = Machine::new();
    let output = machine
        .command("", &["link", "https://cache.example.com/", "--team", "web"])
        .env_remove("AXLE_REMOTE_CACHE_URL")
        .output()
        .expect("the axle binary runs");
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output).trim(),
        "Linked this repository to the remote cache at https://cache.example.com for the team web and saved the address in axle.toml. Log in with axle login, or set AXLE_REMOTE_CACHE_TOKEN in CI."
    );
    let written = std::fs::read_to_string(machine.checkout.path().join("axle.toml"))
        .expect("axle.toml is written");
    assert_eq!(
        written,
        "[cache.remote]\nurl = \"https://cache.example.com\"\nteam = \"web\"\n"
    );
    let output = machine
        .command(
            "",
            &["link", "https://cache.example.com", "--team", "../up"],
        )
        .env_remove("AXLE_REMOTE_CACHE_URL")
        .output()
        .expect("the axle binary runs");
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("isn't a valid name"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn ci_and_a_laptop_share_an_s3_bucket() {
    let fake = axle_test_utils::FakeS3::start();
    let variables = fake.variables();
    let aws: Vec<(&str, &str)> = variables
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let ci = Machine::new();
    let first = ci.run("s3://cache/axle", &aws);
    assert_eq!(named(&first, "cache-stored").len(), 2, "{first:?}");
    assert_eq!(fake.objects().len(), 2);
    let laptop = Machine::new();
    let second = laptop.run("s3://cache/axle", &aws);
    let hits = named(&second, "cache-hit");
    assert_eq!(hits.len(), 2, "{second:?}");
    assert!(hits.iter().all(|event| event["source"] == "remote"));
    assert_eq!(fake.unsigned(), 0);
}

#[test]
fn ci_and_a_laptop_share_an_azure_container() {
    let fake = axle_test_utils::FakeAzure::start(axle_test_utils::AzureAccess::Key);
    let variables = fake.variables();
    let azure: Vec<(&str, &str)> = variables
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let url = format!("{}/axle", fake.url("cache"));
    let first = Machine::new().run(&url, &azure);
    assert_eq!(named(&first, "cache-stored").len(), 2, "{first:?}");
    assert_eq!(fake.blobs().len(), 2);
    let second = Machine::new().run(&url, &azure);
    let hits = named(&second, "cache-hit");
    assert_eq!(hits.len(), 2, "{second:?}");
    assert!(hits.iter().all(|event| event["source"] == "remote"));
    assert_eq!(fake.refused(), 0);
}

fn stored(folder: &std::path::Path) -> usize {
    std::fs::read_dir(folder).map_or(0, |entries| {
        entries
            .flatten()
            .map(|entry| {
                let path = entry.path();
                if path.is_dir() {
                    stored(&path)
                } else {
                    usize::from(
                        path.extension()
                            .is_some_and(|extension| extension == "axle"),
                    )
                }
            })
            .sum()
    })
}

#[test]
fn cleans_signed_and_encrypted_entries_without_the_keys_once_confirmed() {
    let remote = repo(&[]);
    let toml = "[cache.remote]\nsignature = true\nencryption = true\n";
    let ci = Machine::new();
    std::fs::write(ci.checkout.path().join("axle.toml"), toml).expect("written");
    ci.run(
        remote.path(),
        &[
            ("AXLE_REMOTE_CACHE_SIGNATURE_KEY", SECRET),
            ("AXLE_REMOTE_CACHE_ENCRYPTION_KEY", SECRET),
        ],
    );
    assert_eq!(stored(remote.path()), 2);

    let laptop = Machine::new();
    std::fs::write(laptop.checkout.path().join("axle.toml"), toml).expect("written");
    let unasked = laptop
        .command(remote.path(), &["cache", "clean", "--remote"])
        .output()
        .expect("the axle binary runs");
    assert!(!unasked.status.success());
    assert!(
        stderr(&unasked).contains("there's no terminal to ask whether to remove every entry"),
        "{}",
        stderr(&unasked)
    );
    assert_eq!(stored(remote.path()), 2);

    let cleaned = laptop
        .command(remote.path(), &["cache", "clean", "--remote", "--yes"])
        .output()
        .expect("the axle binary runs");
    assert!(cleaned.status.success(), "{}", stderr(&cleaned));
    assert!(
        stdout(&cleaned).starts_with("Removed 2 entries from the remote cache at"),
        "{}",
        stdout(&cleaned)
    );
    assert_eq!(stored(remote.path()), 0);
}

#[test]
fn asks_before_cleaning_the_remote_cache() {
    let remote = repo(&[]);
    let ci = Machine::new();
    ci.run(remote.path(), &[]);
    let laptop = Machine::new();
    let url = remote.path().display().to_string();
    let config = laptop.config.path().display().to_string();
    let env = [
        ("AXLE_REMOTE_CACHE_URL", url.as_str()),
        ("AXLE_CONFIG_DIR", config.as_str()),
    ];
    let args = ["cache", "clean", "--remote", "--older-than", "7d"];
    let kept = axle_test_utils::Terminal::start(
        env!("CARGO_BIN_EXE_axle"),
        laptop.checkout.path(),
        &args,
        &env,
    );
    let _ = kept.wait_for("Remove the entries older than 7 days of the team default");
    kept.press("n");
    let finished = kept.finish();
    assert_eq!(finished.code, 0, "{}", finished.screen);
    assert!(finished.screen.contains("Nothing was removed."));
    assert_eq!(stored(remote.path()), 2);

    let removed = axle_test_utils::Terminal::start(
        env!("CARGO_BIN_EXE_axle"),
        laptop.checkout.path(),
        &args[..3],
        &env,
    );
    let _ = removed.wait_for("Remove every entry of the team default");
    removed.press("y");
    let finished = removed.finish();
    assert_eq!(finished.code, 0, "{}", finished.screen);
    assert!(
        finished.screen.contains("Removed 2 entries"),
        "{}",
        finished.screen
    );
    assert_eq!(stored(remote.path()), 0);
}

#[test]
fn only_a_token_that_may_write_cleans_the_remote_cache() {
    let (_storage, running) = server();
    let url = running.url();
    let ci = Machine::new();
    ci.run(&url, &[("AXLE_REMOTE_CACHE_TOKEN", WRITER)]);
    let clean = |token: &str| {
        ci.command(&url, &["cache", "clean", "--remote", "--yes"])
            .env("AXLE_REMOTE_CACHE_TOKEN", token)
            .output()
            .expect("the axle binary runs")
    };
    let refused = clean(READER);
    assert!(!refused.status.success());
    assert!(
        stderr(&refused).contains("the token may only read from the remote cache at"),
        "{}",
        stderr(&refused)
    );
    let cleaned = clean(WRITER);
    assert!(cleaned.status.success(), "{}", stderr(&cleaned));
    assert!(
        stdout(&cleaned).starts_with("Removed 2 entries"),
        "{}",
        stdout(&cleaned)
    );
}

#[test]
fn says_when_there_is_no_remote_cache_to_clean() {
    let machine = Machine::new();
    let output = machine
        .command("", &["cache", "clean", "--remote", "--yes"])
        .output()
        .expect("the axle binary runs");
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("no remote cache is set up"),
        "{}",
        stderr(&output)
    );
}
