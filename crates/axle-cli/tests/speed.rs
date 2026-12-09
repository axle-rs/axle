use std::process::Command;
use std::time::{Duration, Instant};

use axle_test_utils::{Terminal, axle_command, borrowed, fastest, git_repo, repo, stderr};

const PACKAGES: usize = 1000;
const BUILD: &str = r#"const fs = require("fs");
fs.mkdirSync("dist", { recursive: true });
for (const name of ["index.js", "index.d.ts", "index.js.map"]) {
    fs.writeFileSync("dist/" + name, require(process.cwd() + "/package.json").name);
}
"#;

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing is only meaningful in a release build"
)]
fn prints_its_version_in_under_20_ms() {
    let time = fastest(20, || {
        let started = Instant::now();
        let output = Command::new(env!("CARGO_BIN_EXE_axle"))
            .arg("--version")
            .output()
            .expect("the axle binary runs");
        let elapsed = started.elapsed();
        assert!(output.status.success());
        elapsed
    });
    assert!(time < Duration::from_millis(20), "took {time:?}");
}

#[test]
#[cfg_attr(
    any(debug_assertions, not(target_os = "linux")),
    ignore = "timing is only meaningful in a release build on Linux, where Git and file access are quick"
)]
fn replays_a_thousand_packages_from_the_cache_in_under_300_ms() {
    let mut files = vec![
        (
            "package.json".to_owned(),
            r#"{ "private": true, "workspaces": ["packages/*"] }"#.to_owned(),
        ),
        (".gitignore".to_owned(), "dist/\n".to_owned()),
        ("build.js".to_owned(), BUILD.to_owned()),
    ];
    for index in 0..PACKAGES {
        let dependency = if index > 0 {
            format!(r#""p{}": "*""#, index / 10)
        } else {
            String::new()
        };
        files.push((
            format!("packages/p{index}/package.json"),
            format!(r#"{{ "name": "p{index}", "scripts": {{ "build": "node ../../build.js" }}, "dependencies": {{ {dependency} }} }}"#),
        ));
    }
    let dir = git_repo(&borrowed(&files));
    let cache = repo(&[]);
    let run = || {
        let output = axle_command(
            env!("CARGO_BIN_EXE_axle"),
            dir.path(),
            &["run", "build", "--output-logs", "none"],
        )
        .env_remove("AXLE_CACHE")
        .env("AXLE_CACHE_DIR", cache.path())
        .output()
        .expect("the axle binary runs");
        assert!(output.status.success(), "{}", stderr(&output));
        output
    };
    run();
    let time = fastest(3, || {
        let started = Instant::now();
        let output = run();
        let elapsed = started.elapsed();
        let summary = String::from_utf8_lossy(&output.stdout);
        assert!(summary.contains("all 1000 from the cache"), "{summary}");
        elapsed
    });
    assert!(time < Duration::from_millis(300), "took {time:?}");
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing is only meaningful in a release build"
)]
fn shows_half_a_million_lines_in_the_terminal_ui_at_most_half_again_as_slow_as_a_terminal() {
    let project = |name: &str| {
        (
            format!("tools/{name}/axle.toml"),
            format!(
                "name = \"{name}\"

[tasks.print]
command = \"node ../../print.js\"
"
            ),
        )
    };
    let files = [
        (
            "axle.toml".to_owned(),
            "projects = [\"tools/*\"]
"
            .to_owned(),
        ),
        (
            "package.json".to_owned(),
            r#"{ "private": true }"#.to_owned(),
        ),
        (
            "print.js".to_owned(),
            "for (let line = 0; line < 250000; line++) console.log(`line ${line}`);
"
            .to_owned(),
        ),
        project("one"),
        project("two"),
    ];
    let dir = git_repo(&borrowed(&files));
    let node = which::which("node").expect("node is installed");
    let node = node.to_str().expect("a readable path");
    let print = dir.path().join("print.js");
    let print = print.to_str().expect("a readable path");
    let direct = fastest(3, || {
        let started = Instant::now();
        let terminals = [0, 1].map(|_| Terminal::start(node, dir.path(), &[print], &[]));
        for terminal in terminals {
            assert_eq!(terminal.finish().code, 0);
        }
        started.elapsed()
    });
    let shown = fastest(3, || {
        let started = Instant::now();
        let finished = Terminal::start(
            env!("CARGO_BIN_EXE_axle"),
            dir.path(),
            &["run", "print", "--ui", "tui"],
            &[],
        )
        .finish();
        let elapsed = started.elapsed();
        assert_eq!(finished.code, 0, "{}", finished.screen);
        assert!(finished.seen.contains("\x1b[?1049h"), "{}", finished.seen);
        elapsed
    });
    assert!(
        shown.as_secs_f64() <= direct.as_secs_f64() * 1.5,
        "the terminal UI took {shown:?}, a terminal alone {direct:?}"
    );
}
