use std::fs;
use std::path::Path;

use axle_test_utils::{TempDir, axle, git_repo, repo, stderr, stdout};

const BUILD: &str = "const fs = require('fs')\nfs.mkdirSync('dist', { recursive: true })\nfs.writeFileSync('dist/out.txt', 'built')\nconsole.log('built')\n";

struct Setup {
    dir: TempDir,
    cache: TempDir,
}

fn setup(toml: &str) -> Setup {
    let files = [
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (".gitignore", "dist/\nnode_modules/\n.axle/\nout/\n"),
        ("axle.toml", toml),
        ("tsconfig.base.json", "{}"),
        ("README.md", "# root"),
        (
            "packages/ui/package.json",
            r#"{ "name": "ui", "scripts": { "build": "node build.js" } }"#,
        ),
        ("packages/ui/build.js", BUILD),
        ("packages/ui/src/button.ts", "export const button = 1"),
        ("packages/ui/src/button.test.ts", "test('button')"),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "node build.js" }, "dependencies": { "ui": "*" } }"#,
        ),
        ("packages/web/build.js", BUILD),
        ("packages/web/src/page.ts", "export const page = 1"),
        ("packages/web/src/page.test.ts", "test('page')"),
        ("packages/web/README.md", "# web"),
    ];
    Setup {
        dir: git_repo(&files),
        cache: repo(&[]),
    }
}

impl Setup {
    fn run(&self, args: &[&str]) -> String {
        let cache = self.cache.path().to_str().unwrap_or_default();
        let output = axle!(
            self.dir.path(),
            args,
            &[("AXLE_CACHE", "local:rw"), ("AXLE_CACHE_DIR", cache)]
        );
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        stdout(&output)
    }

    fn cached(&self) -> Vec<String> {
        let text = self.run(&["run", "build"]);
        let mut tasks: Vec<String> = text
            .lines()
            .filter(|line| line.contains("cached, replaying output"))
            .filter_map(|line| line.split_whitespace().next())
            .map(ToOwned::to_owned)
            .collect();
        tasks.sort_unstable();
        tasks
    }

    fn change(&self, file: &str) {
        let path = self.dir.path().join(file);
        let before = fs::read_to_string(&path).unwrap_or_default();
        fs::write(path, format!("{before}\n// changed")).expect("the file is written");
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }
}

const SETS: &str = r#"
[inputs]
production = ["default", "!**/*.test.ts"]

[tasks.build]
inputs = ["production", "^production", "{root}/tsconfig.base.json"]
outputs = ["dist/**"]
"#;

#[test]
fn runs_a_task_again_only_when_one_of_its_inputs_changes() {
    let setup = setup(SETS);
    assert_eq!(setup.cached(), Vec::<String>::new());
    assert_eq!(setup.cached(), ["ui#build", "web#build"]);
    setup.change("packages/web/src/page.test.ts");
    setup.change("packages/ui/src/button.test.ts");
    assert_eq!(setup.cached(), ["ui#build", "web#build"]);
    setup.change("packages/web/src/page.ts");
    assert_eq!(setup.cached(), ["ui#build"]);
    setup.change("packages/ui/src/button.ts");
    assert_eq!(setup.cached(), Vec::<String>::new());
    setup.change("tsconfig.base.json");
    assert_eq!(setup.cached(), Vec::<String>::new());
}

#[test]
fn counts_only_the_global_inputs_among_files_outside_every_package() {
    let setup = setup("globalInputs = [\"tsconfig.base.json\"]\n");
    setup.cached();
    setup.change("README.md");
    assert_eq!(setup.cached(), ["ui#build", "web#build"]);
    setup.change("tsconfig.base.json");
    assert_eq!(setup.cached(), Vec::<String>::new());
}

#[test]
fn stores_and_restores_outputs_from_the_repository_root() {
    let setup = setup("[tasks.build]\noutputs = [\"dist/**\", \"{root}/out/**\"]\n");
    fs::write(
        setup.path().join("packages/web/build.js"),
        format!("{BUILD}fs.mkdirSync('../../out', {{ recursive: true }})\nfs.writeFileSync('../../out/web.txt', 'web')\n"),
    )
    .expect("the build script is written");
    setup.cached();
    fs::remove_dir_all(setup.path().join("out")).expect("the output is removed");
    fs::remove_dir_all(setup.path().join("packages/web/dist")).expect("the output is removed");
    assert_eq!(setup.cached(), ["ui#build", "web#build"]);
    assert_eq!(
        fs::read_to_string(setup.path().join("out/web.txt")).expect("restored"),
        "web"
    );
    assert!(setup.path().join("packages/web/dist/out.txt").is_file());
}

#[test]
fn explains_each_mistake_in_the_inputs() {
    let cases = [
        (
            "[tasks.build]\ninputs = [\"^prod\"]\n",
            "error: axle.toml has a mistake at line 2, column 11: ^prod names no input set; the sets are default\n",
        ),
        (
            "[inputs]\na = [\"b\"]\nb = [\"a\"]\n",
            "error: axle.toml has a mistake at line 3, column 6: input sets include each other in a circle: a → b → a\n",
        ),
        (
            "[inputs]\na = [\"^default\"]\n",
            "error: axle.toml has a mistake at line 2, column 6: an entry starting with ^ only goes in a task's inputs\n",
        ),
        (
            "[tasks.build]\ninputs = [\"src/[\"]\n",
            "error: the input \"src/[\" at line 2, column 11 of axle.toml isn't a valid pattern: unclosed character class; missing ']'\n",
        ),
    ];
    for (toml, error) in cases {
        let setup = setup(toml);
        let output = axle!(setup.path(), &["run", "build"]);
        assert_eq!(output.status.code(), Some(1));
        assert!(stderr(&output).starts_with(error), "{}", stderr(&output));
    }
}

const VERSION: &str = "node -p \"require('fs').readFileSync('out/version.txt', 'utf8')\"";

#[test]
fn runs_a_task_again_when_the_output_of_a_command_input_changes() {
    let setup = setup(&format!(
        "[tasks.build]\ninputs = [\"default\", {{ command = \"{}\" }}]\noutputs = [\"dist/**\"]\n",
        VERSION.replace('"', "\\\"")
    ));
    let version = |text: &str| {
        fs::create_dir_all(setup.path().join("out")).expect("the folder is made");
        fs::write(setup.path().join("out/version.txt"), text).expect("the version is written");
    };
    version("1.0.0");
    assert_eq!(setup.cached(), Vec::<String>::new());
    assert_eq!(setup.cached(), ["ui#build", "web#build"]);
    version("2.0.0");
    let why = setup.run(&["why", "miss", "web#build"]);
    assert!(
        why.contains(&format!("the output of `{VERSION}` changed")),
        "{why}"
    );
    assert_eq!(setup.cached(), Vec::<String>::new());
    assert_eq!(setup.cached(), ["ui#build", "web#build"]);
    let show = axle!(setup.path(), &["show", "web"]);
    assert!(
        stdout(&show).contains(&format!("default, {{ command = \"{VERSION}\" }}")),
        "{}",
        stdout(&show)
    );
}

#[test]
fn stops_when_a_command_input_fails() {
    let setup = setup(
        "[tasks.build]\ninputs = [\"default\", { command = 'node -e \"process.exit(3)\"' }]\n",
    );
    let output = axle!(setup.path(), &["run", "build"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "error: the input command `node -e \"process.exit(3)\"` failed with exit code 3, so Axle can't hash the tasks that use it\n\
         hint: Run the command by itself at the repository root to see what went wrong, or fix it in inputs in axle.toml.\n"
    );
}

#[test]
fn uses_the_outputs_of_dependencies_instead_of_their_hashes() {
    let setup =
        setup("[tasks.build]\ninputs = [\"default\", \"^outputs\"]\noutputs = [\"dist/**\"]\n");
    assert_eq!(setup.cached(), Vec::<String>::new());
    let dry = setup.run(&["run", "build", "--dry"]);
    assert!(
        dry.contains("  Hash:       after dependencies\n  Cache:      after dependencies"),
        "{dry}"
    );
    setup.change("packages/ui/src/button.ts");
    assert_eq!(setup.cached(), ["web#build"]);
    setup.change("packages/web/src/page.ts");
    assert_eq!(setup.cached(), ["ui#build"]);
}

#[test]
fn refuses_outputs_of_a_dependency_that_declares_none() {
    let setup = setup("[tasks.build]\ninputs = [\"default\", \"^outputs\"]\n");
    let output = axle!(setup.path(), &["run", "build"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "error: web#build uses ^outputs in its inputs, but ui#build, which it waits for, doesn't declare its outputs\n\
         hint: Declare the outputs of ui#build in axle.toml, such as outputs = [\"dist/**\"], or take ^outputs out of the inputs.\n"
    );
}
