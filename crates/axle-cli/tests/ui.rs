use std::fs;
use std::time::{Duration, Instant};

use axle_test_utils::{Finished, TempDir, Terminal, axle, repo, stdout};

const DEV: &str = r#"console.log("listening as " + process.pid);
setInterval(() => {}, 1000);
"#;
const ONE_PRESS: Duration = Duration::from_secs(4);
const ALTERNATE_SCREEN: &str = "\x1b[?1049h";

fn workspace() -> TempDir {
    repo(&[
        (
            "package.json",
            r#"{ "private": true, "workspaces": ["packages/*"] }"#,
        ),
        ("dev.js", DEV),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "dev": "node ../../dev.js", "build": "echo built web", "check": "echo checked web" } }"#,
        ),
        (
            "packages/api/package.json",
            r#"{ "name": "api", "scripts": { "build": "echo built api", "check": "node -e \"console.log('broken api'); process.exit(3)\"" } }"#,
        ),
        (
            "packages/api/axle.toml",
            "[tasks.check]\ndependsOn = [\"web#check\"]\n",
        ),
    ])
}

fn start(dir: &TempDir, args: &[&str], env: &[(&str, &str)]) -> Terminal {
    Terminal::start(env!("CARGO_BIN_EXE_axle"), dir.path(), args, env)
}

fn run(dir: &TempDir, args: &[&str], env: &[(&str, &str)]) -> Finished {
    start(dir, args, env).finish()
}

fn listening(screen: &str) -> Option<&str> {
    screen
        .split("listening as ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
}

fn summary(screen: &str) -> &str {
    screen
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .and_then(|line| line.split(" in ").next())
        .unwrap_or_default()
}

#[test]
fn restarts_a_dev_server_and_stops_the_run_from_the_keyboard() {
    let dir = workspace();
    let terminal = start(&dir, &["run", "dev", "--ui", "tui"], &[]);
    let first = terminal.wait_for("listening as");
    let first = listening(&first).expect("a process id").to_owned();
    terminal.press("r");
    let _ = terminal.wait_until("a new dev server", |screen| {
        listening(screen).is_some_and(|id| id != first)
    });
    terminal.press("q");
    let finished = terminal.finish();
    assert_eq!(finished.code, 130, "{}", finished.screen);
    assert!(
        finished.seen.contains(ALTERNATE_SCREEN),
        "{}",
        finished.seen
    );
    assert!(
        finished.screen.contains("Stopped 1 task in "),
        "{}",
        finished.screen
    );
}

#[test]
#[cfg_attr(
    windows,
    ignore = "Windows passes an ignored Ctrl+C down from the parent process, as some automated shells set it"
)]
fn stops_every_task_with_one_press_of_q() {
    let dir = workspace();
    let terminal = start(&dir, &["run", "dev", "--ui", "tui"], &[]);
    let _ = terminal.wait_for("listening as");
    let pressed = Instant::now();
    terminal.press("q");
    let finished = terminal.finish();
    assert!(
        pressed.elapsed() < ONE_PRESS,
        "took {:?}",
        pressed.elapsed()
    );
    assert_eq!(finished.code, 130, "{}", finished.screen);
}

#[test]
fn names_the_command_in_the_title_of_axle_exec() {
    let dir = workspace();
    let terminal = start(
        &dir,
        &["exec", "--ui", "tui", "--", "node", "../../dev.js"],
        &[],
    );
    let screen = terminal.wait_for("listening as");
    assert!(screen.contains("axle exec node ../../dev.js"), "{screen}");
    terminal.press("q");
    let finished = terminal.finish();
    assert_eq!(finished.code, 130, "{}", finished.screen);
}

#[test]
fn ends_with_the_same_result_as_labelled_lines() {
    let dir = workspace();
    for (task, code) in [("build", 0), ("check", 3)] {
        let shown = run(&dir, &["run", task, "--ui", "tui"], &[]);
        let streamed = run(&dir, &["run", task, "--ui", "stream"], &[]);
        assert!(shown.seen.contains(ALTERNATE_SCREEN), "{}", shown.seen);
        assert!(
            !streamed.seen.contains(ALTERNATE_SCREEN),
            "{}",
            streamed.seen
        );
        assert_eq!(
            (shown.code, streamed.code),
            (code, code),
            "{}",
            shown.screen
        );
        assert_eq!(summary(&shown.screen), summary(&streamed.screen));
    }
    let failed = run(&dir, &["run", "check", "--ui", "tui"], &[]);
    assert!(
        failed.screen.contains("api#check  broken api"),
        "{}",
        failed.screen
    );
    assert!(!failed.screen.contains("checked web"), "{}", failed.screen);
}

#[test]
fn shows_the_view_by_default_unless_turned_off() {
    let dir = workspace();
    let shown = run(&dir, &["run", "build"], &[]);
    assert!(shown.seen.contains(ALTERNATE_SCREEN), "{}", shown.seen);
    for ci in ["", "0", "false", "False"] {
        let shown = run(&dir, &["run", "build"], &[("CI", ci)]);
        assert!(
            shown.seen.contains(ALTERNATE_SCREEN),
            "{ci}: {}",
            shown.seen
        );
    }
    let streamed = run(&dir, &["run", "build"], &[("AXLE_UI", "stream")]);
    assert!(
        !streamed.seen.contains(ALTERNATE_SCREEN),
        "{}",
        streamed.seen
    );
}

#[test]
fn leaves_the_view_out_where_it_cannot_help() {
    let dir = workspace();
    for (args, env) in [
        (&["run", "build", "--ui", "tui", "--json"][..], &[][..]),
        (&["run", "build", "--ui", "tui", "--dry"], &[]),
        (
            &["run", "build", "--ui", "tui", "--output-logs", "none"],
            &[],
        ),
        (&["run", "web#build", "--ui", "tui"], &[]),
        (&["run", "build", "--ui", "tui"], &[("CI", "true")]),
    ] {
        let finished = run(&dir, args, env);
        assert_eq!(finished.code, 0, "{args:?}: {}", finished.screen);
        assert!(
            !finished.seen.contains(ALTERNATE_SCREEN),
            "{args:?}: {}",
            finished.seen
        );
    }
    let output = axle!(dir.path(), &["run", "build", "--ui", "tui"]);
    assert!(output.status.success());
    assert!(stdout(&output).contains("web#build  built web"));
}

#[test]
fn writes_the_log_file_behind_the_view() {
    let dir = workspace();
    let logs = repo(&[]);
    let log = logs.path().join("run.log");
    let path = log.to_str().expect("a readable path");
    let shown = run(
        &dir,
        &["run", "build", "--ui", "tui", "--log-file", path],
        &[],
    );
    assert!(shown.seen.contains(ALTERNATE_SCREEN), "{}", shown.seen);
    let text = fs::read_to_string(&log).expect("the log");
    for line in ["web#build  built web\n", "api#build  built api\n"] {
        assert!(text.contains(line), "{line}\n{text:?}");
    }
    assert!(text.contains("\n2 tasks passed in "), "{text}");
    assert!(!text.contains('\u{1b}'), "{text:?}");
}

#[test]
fn caches_what_the_view_showed_as_plain_lines() {
    let dir = workspace();
    let store = repo(&[]);
    let cache = store.path().to_str().expect("a readable path");
    let env = [("AXLE_CACHE", "local:rw"), ("AXLE_CACHE_DIR", cache)];
    let shown = run(&dir, &["run", "build", "--ui", "tui"], &env);
    assert_eq!(shown.code, 0, "{}", shown.screen);
    let output = axle!(dir.path(), &["run", "build"], &env);
    let text = stdout(&output);
    assert!(text.contains("all 2 from the cache"), "{text}");
    for line in ["web#build  built web\n", "api#build  built api\n"] {
        assert!(text.contains(line), "{text}");
    }
    assert!(!text.contains("\x1b["), "{text}");
}
