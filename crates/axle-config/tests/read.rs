use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use axle_config::{
    Access, Affected, Age, CacheMode, Check, Ci, Concurrency, Config, Continue, Contributed, Error,
    Expanded, Pattern, PluginEntry, Pool, Project, ReleaseGroup, ReleaseMode, Scope, Size, Source,
    Timeout, VersionSource, read_ci, read_projects, read_root, schema,
};
use axle_test_utils::repo;

const FULL: &str = r#"
globalEnv = ["API_URL"]
globalPassThroughEnv = ["AWS_PROFILE"]
frameworkEnv = false

[tasks.build]
dependsOn = ["^build", "codegen"]
outputs = ["dist/**", "!dist/**/*.map"]
env = ["SENTRY_RELEASE"]
arguments = ["--minify"]
setEnv = { NODE_ENV = "production" }

[tasks.dev]
persistent = true
with = ["api#dev"]
ready = { port = 3000, timeout = 30 }
restart = true

[tasks.e2e]
exclusive = true
retries = 2
timeout = "1h"

[tasks.login]
interactive = true

[tasks.deploy]
cache = false

[tasks.unit]
arguments = ["related", "{changedFiles}"]
fallbackArguments = ["run"]
testFiles = ["src/**/*.check.ts"]

[run]
concurrency = "50%"
continue = "dependencies-successful"
logOrder = "grouped"
outputLogs = "errors-only"
envMode = "loose"

[cache]
mode = "local:r"
dir = ".axle/cache"
maxAge = "7d"
maxSize = "20GB"

[cache.remote]
url = "https://cache.example.com"
team = "web"
signature = true
encryption = true
timeout = "45s"

[hooks]
before = ["node login.mjs"]
after = ["node upload.mjs"]

[watch]
ignore = ["**/*.log"]

[ci]
setup = "pnpm install --frozen-lockfile"
prepare = ["rustup show", "corepack enable"]
env = { NODE_OPTIONS = "--max-old-space-size=4096" }
silence = "10m"
size = "large"
image = "node-24"
tasks = ["build", "test"]
after = ["node publish.mjs"]
machines = 3
branches = ["main", "release/*"]
pullRequests = false

[ci.pools.heavy]
machines = 2
size = "xlarge"
tasks = ["build"]

[ci.pools.spare]
"#;

fn read(root: &Path, folders: &[&str]) -> Result<Config, Error> {
    read_projects(root, read_root(root)?, folders)
}

fn config(files: &[(&str, &str)], folders: &[&str]) -> Config {
    let dir = repo(files);
    read(dir.path(), folders).expect("the files are read")
}

fn mistake(files: &[(&str, &str)], folders: &[&str]) -> Error {
    let dir = repo(files);
    read(dir.path(), folders).expect_err("a file has a mistake")
}

fn file(path: &str, line: usize) -> Source {
    Source::File {
        path: path.to_owned(),
        line,
    }
}

#[test]
fn reads_every_key() {
    let dir = repo(&[("axle.toml", FULL)]);
    let config = read(dir.path(), &[]).expect("the file is read");
    assert_eq!(config.global_env, ["API_URL"]);
    assert_eq!(config.global_pass_through_env, ["AWS_PROFILE"]);
    assert!(!config.framework_env);
    let build = config.task(".", "build", None);
    assert_eq!(
        build.depends_on(),
        Some(&["^build".to_owned(), "codegen".to_owned()][..])
    );
    assert_eq!(
        build.outputs(),
        Some(&["dist/**".to_owned(), "!dist/**/*.map".to_owned()][..])
    );
    assert_eq!(build.env(), ["SENTRY_RELEASE"]);
    assert_eq!(build.arguments(), ["--minify"]);
    assert_eq!(build.set_env["NODE_ENV"].value, "production");
    assert!(build.cache());
    let dev = config.task(".", "dev", None);
    assert_eq!(dev.persistent(), Some(true));
    assert_eq!(dev.with(), ["api#dev"]);
    assert!(dev.restarts());
    let ready = dev.ready.expect("dev has a ready check");
    assert_eq!(ready.check.value, Check::Port(3000));
    assert_eq!(ready.timeout.value, 30);
    let e2e = config.task(".", "e2e", None);
    assert!(e2e.exclusive());
    assert_eq!(e2e.retries(), 2);
    assert_eq!(e2e.timeout(), Some(Duration::from_hours(1)));
    assert_eq!(build.retries(), 0);
    assert_eq!(build.timeout(), None);
    let login = config.task(".", "login", None);
    assert!(login.interactive());
    assert!(!login.cache());
    assert!(!config.task(".", "deploy", None).cache());
    let unit = config.task(".", "unit", None);
    assert!(unit.names_files());
    assert!(!build.names_files());
    assert_eq!(unit.fallback_arguments(), Some(&["run".to_owned()][..]));
    assert_eq!(
        unit.test_files(),
        Some(&["src/**/*.check.ts".to_owned()][..])
    );
    assert_eq!(config.task(".", "test", None), axle_config::Task::default());
    let run = &config.run;
    assert_eq!(
        run.concurrency.as_ref().map(|found| found.value),
        Concurrency::parse("50%")
    );
    assert_eq!(
        run.r#continue.as_ref().map(|found| found.value),
        Some(Continue::DependenciesSuccessful)
    );
    let cache = &config.cache;
    assert_eq!(
        cache.mode.as_ref().map(|found| found.value),
        CacheMode::parse("local:r")
    );
    assert_eq!(
        cache.dir.as_ref().map(|found| found.value.clone()),
        Some(dir.path().join(".axle/cache"))
    );
    assert_eq!(
        cache.max_age.as_ref().map(|found| found.value),
        Some(Age(Duration::from_hours(168)))
    );
    assert_eq!(
        cache.max_size.as_ref().map(|found| found.value),
        Some(Size(20_000_000_000))
    );
    let remote = &cache.remote;
    assert_eq!(
        remote.url.as_ref().map(|found| found.value.as_str()),
        Some("https://cache.example.com")
    );
    assert_eq!(
        remote.team.as_ref().map(|found| found.value.as_str()),
        Some("web")
    );
    assert_eq!(
        remote.signature.as_ref().map(|found| found.value),
        Some(true)
    );
    assert_eq!(
        remote.encryption.as_ref().map(|found| found.value),
        Some(true)
    );
    assert_eq!(
        remote.timeout.as_ref().map(|found| found.value),
        Some(Timeout(Duration::from_secs(45)))
    );
    assert_eq!(config.hooks.before, ["node login.mjs"]);
    assert_eq!(config.hooks.after, ["node upload.mjs"]);
    assert_eq!(config.watch.ignore, ["**/*.log"]);
}

#[test]
fn reads_the_cache_modes() {
    let read = Access {
        read: true,
        write: false,
    };
    let mode = |local, remote| Some(CacheMode { local, remote });
    assert_eq!(CacheMode::parse("local:rw"), mode(Access::ALL, Access::ALL));
    assert_eq!(
        CacheMode::parse("local:rw,remote:r"),
        mode(Access::ALL, read)
    );
    assert_eq!(
        CacheMode::parse("remote:off"),
        mode(Access::ALL, Access::NONE)
    );
    assert_eq!(CacheMode::parse("none"), Some(CacheMode::NONE));
    for wrong in ["local", "local:x", "remote:r,remote:w", "cloud:rw", ""] {
        assert_eq!(CacheMode::parse(wrong), None, "{wrong}");
    }
    assert_eq!(
        CacheMode::parse("remote:r").map(|mode| mode.to_string()),
        Some("local:rw,remote:r".to_owned())
    );
}

#[test]
fn reads_a_remote_folder_from_the_root() {
    let dir = repo(&[("axle.toml", "[cache.remote]\nurl = \"../shared\"\n")]);
    let config = read(dir.path(), &[]).expect("the files are read");
    assert_eq!(
        config.cache.remote.url.map(|found| found.value),
        Some(dir.path().join("../shared").display().to_string())
    );
    assert_eq!(CacheMode::parse("local:rw, remote:r"), None);
}

#[test]
fn uses_the_defaults_without_a_file() {
    let config = config(&[("package.json", "{}")], &["packages/web"]);
    assert_eq!(config.global_env, Vec::<String>::new());
    assert!(config.framework_env);
    assert_eq!(config.run, axle_config::Run::default());
    assert!(config.task("packages/web", "build", None).cache());
    assert_eq!(config.hooks.before, Vec::<String>::new());
}

#[test]
fn lets_a_package_override_the_root_and_names_where_each_setting_came_from() {
    let config = config(
        &[
            (
                "axle.toml",
                "[tasks.build]\noutputs = [\"dist/**\"]\nenv = [\"A\"]\ncache = false\nsetEnv = { A = \"1\", B = \"2\" }\n",
            ),
            (
                "packages/web/axle.toml",
                "[tasks.build]\noutputs = [\"...\", \".next/**\"]\nenv = [\"B\"]\nsetEnv = { B = \"3\" }\n",
            ),
        ],
        &["packages/web", "packages/ui"],
    );
    let web = config.task("packages/web", "build", None);
    let outputs = web.outputs.expect("web has outputs");
    assert_eq!(outputs.value, ["dist/**", ".next/**"]);
    assert_eq!(outputs.from, file("packages/web/axle.toml", 2));
    assert_eq!(outputs.adds_to, [file("axle.toml", 2)]);
    let env = web.env.expect("web has env");
    assert_eq!(env.value, ["B"]);
    assert_eq!(env.from, file("packages/web/axle.toml", 3));
    assert_eq!(env.adds_to, []);
    assert_eq!(web.cache.expect("cache is set").from, file("axle.toml", 4));
    assert_eq!(web.set_env["A"].value, "1");
    assert_eq!(web.set_env["B"].value, "3");
    assert_eq!(web.set_env["B"].from, file("packages/web/axle.toml", 4));
    let ui = config.task("packages/ui", "build", None);
    assert_eq!(ui.outputs(), Some(&["dist/**".to_owned()][..]));
}

#[test]
fn applies_a_variant_over_the_task() {
    let config = config(
        &[
            (
                "axle.toml",
                "[tasks.build]\narguments = [\"--mode\", \"production\"]\n\n[tasks.build.variants.dev]\narguments = [\"--mode\", \"development\"]\n",
            ),
            (
                "web/axle.toml",
                "[tasks.build.variants.dev]\nsetEnv = { NODE_ENV = \"development\" }\n\n[tasks.build.variants.debug]\narguments = [\"...\", \"--debug\"]\n",
            ),
        ],
        &["web"],
    );
    let plain = config.task("web", "build", None);
    assert_eq!(plain.arguments(), ["--mode", "production"]);
    assert!(plain.set_env.is_empty());
    assert_eq!(plain.variants.keys().collect::<Vec<_>>(), ["debug", "dev"]);
    let dev = config.task("web", "build", Some("dev"));
    assert_eq!(dev.arguments(), ["--mode", "development"]);
    assert_eq!(dev.set_env["NODE_ENV"].value, "development");
    let debug = config.task("web", "build", Some("debug"));
    assert_eq!(debug.arguments(), ["--mode", "production", "--debug"]);
    assert_eq!(
        config.task("web", "build", Some("other")).arguments(),
        plain.arguments()
    );
}

#[test]
fn takes_the_description_from_the_closest_file_and_keeps_it_in_variants() {
    let mut config = config(
        &[
            (
                "axle.toml",
                "[tasks.build]\ndescription = \"Builds every package\"\n\n[tasks.build.variants.dev]\narguments = [\"--dev\"]\n",
            ),
            (
                "web/axle.toml",
                "[tasks.build]\ndescription = \"Builds the site\"\n",
            ),
        ],
        &["web", "ui"],
    );
    let web = config.task("web", "build", None);
    assert_eq!(web.description(), Some("Builds the site"));
    assert_eq!(
        web.description.expect("a description").from,
        file("web/axle.toml", 2)
    );
    assert_eq!(
        config.task("ui", "build", Some("dev")).description(),
        Some("Builds every package")
    );
    assert_eq!(config.task("ui", "test", None).description(), None);
    let mut settings = serde_json::Map::new();
    settings.insert("description".to_owned(), "Checks types".into());
    config
        .add_tasks(vec![Contributed {
            plugin: "types".to_owned(),
            project: "ui".to_owned(),
            folder: "ui".to_owned(),
            name: "typecheck".to_owned(),
            command: "tsc".to_owned(),
            settings,
        }])
        .expect("the plugin's task is added");
    let typecheck = config.task("ui", "typecheck", None);
    assert_eq!(typecheck.description(), Some("Checks types"));
    assert_eq!(
        typecheck.description.expect("a description").from,
        Source::Plugin("types".to_owned())
    );
}

#[test]
fn merges_ready_checks_key_by_key() {
    let config = config(
        &[
            ("axle.toml", "[tasks.dev]\nready = { timeout = 90 }\n"),
            (
                "web/axle.toml",
                "[tasks.dev]\nready = { url = \"http://localhost:3000\" }\n",
            ),
            (
                "api/axle.toml",
                "[tasks.dev]\nready = { log = \"listening\" }\n",
            ),
        ],
        &["web", "api", "docs"],
    );
    let web = config
        .task("web", "dev", None)
        .ready
        .expect("web is checked");
    assert_eq!(
        web.check.value,
        Check::Url("http://localhost:3000".to_owned())
    );
    assert_eq!(web.timeout.value, 90);
    let api = config
        .task("api", "dev", None)
        .ready
        .expect("api is checked");
    assert_eq!(api.check.value, Check::Log("listening".to_owned()));
    assert!(config.task("docs", "dev", None).ready.is_none());
}

#[test]
fn lists_the_tasks_a_project_file_gives_a_command() {
    let config = config(
        &[(
            "api/axle.toml",
            "[tasks.build]\ncommand = \"go build\"\n\n[tasks.test]\ncache = false\n",
        )],
        &["api", "web"],
    );
    assert_eq!(config.commands("api"), ["build"]);
    assert_eq!(config.commands("web"), Vec::<&str>::new());
    let build = config
        .task("api", "build", None)
        .command
        .expect("a command");
    assert_eq!(build.value, "go build");
}

#[test]
fn builds_on_presets_in_order() {
    let config = config(
        &[
            (
                "node_modules/@acme/axle-preset/axle.toml",
                "globalEnv = [\"A\"]\n\n[tasks.build]\noutputs = [\"dist/**\"]\ncache = false\n",
            ),
            (
                "config/base.toml",
                "extends = [\"./more.toml\"]\nglobalEnv = [\"...\", \"B\"]\n",
            ),
            ("config/more.toml", "[run]\nconcurrency = 2\n"),
            (
                "axle.toml",
                "extends = [\"@acme/axle-preset\", \"./config/base.toml\"]\n\n[tasks.build]\ncache = true\n",
            ),
        ],
        &[],
    );
    assert_eq!(config.global_env, ["A", "B"]);
    assert_eq!(
        config.run.concurrency.as_ref().map(|found| &found.from),
        Some(&file("config/more.toml", 2))
    );
    let build = config.task(".", "build", None);
    assert_eq!(
        build.outputs.as_ref().expect("outputs").from,
        file("node_modules/@acme/axle-preset/axle.toml", 4)
    );
    assert!(build.cache());
}

#[test]
fn says_when_a_preset_is_missing_or_extends_itself() {
    let missing = mistake(&[("axle.toml", "\nextends = [\"@acme/nothing\"]\n")], &[]);
    assert_eq!(
        missing.to_string(),
        "the preset @acme/nothing that axle.toml:2 extends isn't installed"
    );
    let circle = mistake(
        &[
            ("axle.toml", "extends = [\"./a.toml\"]\n"),
            ("a.toml", "extends = [\"./b.toml\"]\n"),
            ("b.toml", "extends = [\"./a.toml\"]\n"),
        ],
        &[],
    );
    assert_eq!(
        circle.to_string(),
        "presets extend each other in a circle: axle.toml → a.toml → b.toml → a.toml"
    );
    let gone = mistake(&[("axle.toml", "extends = [\"./gone.toml\"]\n")], &[]);
    assert!(matches!(gone, Error::Read { file, .. } if file == "gone.toml"));
}

#[test]
fn keeps_projects_generators_and_plugins_out_of_presets() {
    for (key, preset, at) in [
        (
            "projects",
            "\nprojects = [\"services/*\"]\n",
            "2, column 12",
        ),
        (
            "generators",
            "\n[generators.app]\npath = \"tools/app\"\n",
            "2, column 2",
        ),
        (
            "plugins",
            "\n[plugins.go]\nsource = \"npm:@axle-rs/plugin-go\"\n",
            "2, column 2",
        ),
    ] {
        let error = mistake(
            &[
                ("axle.toml", "extends = [\"./base.toml\"]\n"),
                ("base.toml", preset),
            ],
            &[],
        );
        assert_eq!(
            error.to_string(),
            format!(
                "base.toml has a mistake at line {at}: {key} can only be listed in the repository's own axle.toml, not in a preset"
            )
        );
    }
}

#[test]
fn reads_release_groups_and_tag_formats() {
    let config = config(
        &[(
            "axle.toml",
            "[release]\nmode = \"fixed\"\nversions = \"changes\"\nchangelog = false\ntag = \"release-{version}\"\n\n[[release.groups]]\nname = \"sdk\"\npackages = [\"@acme/sdk-*\"]\nalsoUpdate = [\"sdk/version.txt\"]\n\n[[release.groups]]\nname = \"tools\"\npackages = [\"cli\", \"lint\"]\nmode = \"independent\"\nversions = \"commits\"\ntag = \"{name}-v{version}\"\nchangelog = true\n",
        )],
        &[],
    );
    let release = &config.release;
    assert_eq!(release.tag.as_deref(), Some("release-{version}"));
    assert_eq!(
        release.groups,
        [
            ReleaseGroup {
                name: "sdk".to_owned(),
                packages: vec!["@acme/sdk-*".to_owned()],
                mode: None,
                versions: None,
                tag: None,
                changelog: None,
                also_update: vec!["sdk/version.txt".to_owned()],
            },
            ReleaseGroup {
                name: "tools".to_owned(),
                packages: vec!["cli".to_owned(), "lint".to_owned()],
                mode: Some(ReleaseMode::Independent),
                versions: Some(VersionSource::Commits),
                tag: Some("{name}-v{version}".to_owned()),
                changelog: Some(true),
                also_update: Vec::new(),
            },
        ]
    );
    assert_eq!(
        axle_config::Release::default().groups,
        Vec::<ReleaseGroup>::new()
    );
    let error = mistake(
        &[(
            "axle.toml",
            "[[release.groups]]\nname = \"sdk\"\npackages = [\"sdk\"]\nfixed = true\n",
        )],
        &[],
    );
    assert!(
        error.to_string().contains("unknown field `fixed`"),
        "{error}"
    );
}

#[test]
fn names_the_file_line_and_keys_of_an_unknown_key() {
    let error = mistake(
        &[("web/axle.toml", "[tasks.build]\noutptus = [\"dist/**\"]\n")],
        &["web"],
    );
    assert_eq!(error.location(), Some((2, 1)));
    let message = error.to_string();
    assert!(
        message.starts_with(
            "web/axle.toml has a mistake at line 2, column 1: unknown field `outptus`"
        ),
        "{message}"
    );
    assert!(message.contains("`outputs`"), "{message}");
    let root_only = mistake(&[("web/axle.toml", "[run]\nconcurrency = 2\n")], &["web"]);
    assert!(
        root_only.to_string().contains("unknown field `run`"),
        "{root_only}"
    );
}

#[test]
fn names_the_line_of_a_wrong_value() {
    let cases = [
        ("env = \"API_URL\"\n", (1, 7), "expected"),
        ("[run]\nconcurrency = 0\n", (2, 15), "a number such as 4"),
        (
            "[run]\ncontinue = \"sometimes\"\n",
            (2, 12),
            "dependencies-successful",
        ),
        ("[cache]\nmaxSize = \"20G\"\n", (2, 11), "a size such as"),
        ("[cache]\nmode = \"local\"\n", (2, 8), "local:rw"),
        (
            "[tasks.dev]\nready = { port = 1, log = \"up\" }\n",
            (2, 9),
            "one of port, url or log",
        ),
        (
            "[tasks.dev]\nready = { url = \"https://a\" }\n",
            (2, 17),
            "http://",
        ),
        (
            "[tasks.a.variants.b.variants.c]\ncache = false\n",
            (1, 1),
            "variants of its own",
        ),
        (
            "[tasks.a.variants.b]\ndescription = \"Other\"\n",
            (2, 15),
            "a variant can't have a description of its own",
        ),
        (
            "[tasks.test]\narguments = [\"--files={testFiles}\"]\n",
            (2, 13),
            "{testFiles} has to be an argument of its own",
        ),
        (
            "[tasks.test]\nfallbackArguments = [\"{changedFiles}\"]\n",
            (2, 21),
            "fallbackArguments can't use {changedFiles}",
        ),
        (
            "[tasks.test]\ntestFiles = [\"src/[\"]\n",
            (2, 14),
            "the test file \"src/[\" at line 2, column 14",
        ),
    ];
    for (text, location, reason) in cases {
        let error = mistake(&[("axle.toml", text)], &[]);
        assert_eq!(error.location(), Some(location), "{text}");
        assert!(error.to_string().contains(reason), "{error}");
    }
}

#[test]
fn refuses_an_output_that_is_not_a_glob() {
    let error = mistake(
        &[(
            "axle.toml",
            "[tasks.build]\noutputs = [\"dist/**\", \"!dist/[\"]\n",
        )],
        &[],
    );
    assert!(matches!(&error, Error::InvalidGlob { pattern, .. } if pattern == "!dist/["));
    assert_eq!(error.location(), Some((2, 23)));
}

#[test]
fn says_when_the_file_is_not_toml() {
    let error = mistake(&[("axle.toml", "env = [\n")], &[]);
    assert!(matches!(error, Error::Parse { .. }));
    assert!(
        error.to_string().starts_with("axle.toml has a mistake"),
        "{error}"
    );
}

#[test]
fn ships_an_up_to_date_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../npm/axle/axle.schema.json");
    let generated = schema();
    if std::env::var_os("AXLE_WRITE_SCHEMA").is_some() {
        let text = serde_json::to_string_pretty(&generated).expect("the schema is JSON");
        fs::write(&path, format!("{text}\n")).expect("the schema is written");
    }
    let committed = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        serde_json::from_str::<serde_json::Value>(&committed).ok() == Some(generated),
        "npm/axle/axle.schema.json is out of date; run the axle-config tests with AXLE_WRITE_SCHEMA=1 to update it"
    );
}

const INPUTS: &str = r#"
globalInputs = ["tsconfig.json", "!*.md"]
affected = "projects"
base = "develop"
projects = ["services/*"]

[inputs]
production = ["default", "!**/*.test.ts", { command = "node --version" }]

[tasks.build]
inputs = ["production", "^production", "{root}/babel.config.js", "^outputs", { command = "go version" }]
"#;

fn pattern(scope: Scope, glob: &str, exclude: bool) -> Pattern {
    Pattern {
        scope,
        glob: glob.to_owned(),
        exclude,
    }
}

#[test]
fn expands_named_inputs_and_reads_projects() {
    let config = config(
        &[
            ("axle.toml", INPUTS),
            (
                "services/api/axle.toml",
                "name = \"api\"\ntags = [\"go\"]\nimplicitDependencies = [\"web\"]\n\n[tasks.build]\ncommand = \"go build\"\n",
            ),
        ],
        &[],
    );
    assert_eq!(
        config.affected.as_ref().map(|found| found.value),
        Some(Affected::Projects)
    );
    assert_eq!(
        config.base.as_ref().map(|found| found.value.as_str()),
        Some("develop")
    );
    assert_eq!(
        config.global_patterns(),
        Some(vec![
            pattern(Scope::Root, "tsconfig.json", false),
            pattern(Scope::Root, "*.md", true),
        ])
    );
    let build = config.task(".", "build", None);
    let entries = build.inputs().expect("build declares inputs");
    assert_eq!(
        config.expand(entries),
        Expanded {
            patterns: vec![
                pattern(Scope::Project, "**/*", false),
                pattern(Scope::Project, "**/*.test.ts", true),
                pattern(Scope::Dependencies, "**/*", false),
                pattern(Scope::Dependencies, "**/*.test.ts", true),
                pattern(Scope::Root, "babel.config.js", false),
            ],
            commands: vec!["node --version".to_owned(), "go version".to_owned()],
            outputs: true,
        }
    );
    assert_eq!(
        entries.last().map(ToString::to_string).as_deref(),
        Some("{ command = \"go version\" }")
    );
    assert_eq!(
        serde_json::to_value(entries.last()).ok(),
        Some(serde_json::json!({ "command": "go version" }))
    );
    assert_eq!(
        config.projects,
        [Project {
            name: "api".to_owned(),
            folder: "services/api".to_owned(),
            tasks: vec!["build".to_owned()],
        }]
    );
    let folder = "services/api";
    assert_eq!(
        config.tags(folder).map(|found| found.value),
        Some(vec!["go".to_owned()])
    );
    assert_eq!(
        config
            .implicit_dependencies(folder)
            .map(|found| found.value),
        Some(vec!["web".to_owned()])
    );
}

#[test]
fn lists_plugins_with_their_own_settings() {
    let dir = repo(&[(
        "axle.toml",
        "[plugins.python]\nsource = \"./tools/python\"\ntimeout = 60\nversion = \"3.14\"\n",
    )]);
    let root = read_root(dir.path()).expect("the root file is read");
    assert_eq!(
        root.plugins(),
        [PluginEntry {
            name: "python".to_owned(),
            source: "./tools/python".to_owned(),
            hash: None,
            timeout: Some(60),
            settings: serde_json::Map::from_iter([(
                "version".to_owned(),
                serde_json::Value::String("3.14".to_owned())
            )]),
            capabilities: Vec::new(),
        }]
    );
    let error = mistake(
        &[
            ("axle.toml", "extends = [\"./base.toml\"]\n"),
            (
                "base.toml",
                "[plugins.python]\nsource = \"./tools/python\"\n",
            ),
        ],
        &[],
    );
    assert!(
        error
            .to_string()
            .contains("plugins can only be listed in the repository's own axle.toml"),
        "{error}"
    );
}

#[test]
fn lets_the_repository_override_what_a_plugin_sets() {
    let mut config = config(
        &[
            ("axle.toml", "[tasks.build]\noutputs = [\"dist/**\"]\n"),
            (
                "services/api/axle.toml",
                "[tasks.test]\ncommand = \"pytest\"\n",
            ),
        ],
        &["services/api"],
    );
    let contributed = |name: &str, settings: serde_json::Value| Contributed {
        plugin: "python".to_owned(),
        project: "api".to_owned(),
        folder: "services/api".to_owned(),
        name: name.to_owned(),
        command: format!("uv run {name}"),
        settings: settings.as_object().cloned().unwrap_or_default(),
    };
    config
        .add_tasks(vec![
            contributed(
                "build",
                serde_json::json!({ "outputs": ["out/**"], "cache": false }),
            ),
            contributed("test", serde_json::json!({})),
        ])
        .expect("the tasks are added");
    let build = config.task("services/api", "build", None);
    assert_eq!(
        build.command.map(|found| (found.value, found.from)),
        Some((
            "uv run build".to_owned(),
            Source::Plugin("python".to_owned())
        ))
    );
    assert_eq!(
        build.outputs.map(|found| found.value),
        Some(vec!["dist/**".to_owned()])
    );
    assert_eq!(
        build.cache.map(|found| found.from.to_string()),
        Some("plugin python".to_owned())
    );
    assert_eq!(
        config
            .task("services/api", "test", None)
            .command
            .map(|found| found.value),
        Some("pytest".to_owned())
    );
    assert_eq!(config.commands("services/api"), ["build", "test"]);
    for (settings, reason) in [
        (
            serde_json::json!({ "colour": "blue" }),
            "unknown field `colour`",
        ),
        (
            serde_json::json!({ "outputs": ["dist/["] }),
            "the output \"dist/[\" isn't a valid pattern",
        ),
        (
            serde_json::json!({ "inputs": ["src/["] }),
            "the input \"src/[\" isn't a valid pattern",
        ),
        (
            serde_json::json!({ "inputs": ["^sauce"] }),
            "^sauce names no input set",
        ),
    ] {
        let error = config
            .add_tasks(vec![contributed("lint", settings)])
            .expect_err("a task Axle can't use is refused");
        assert_eq!(error.code(), "plugin-answer-has-a-mistake");
        let start = format!("the plugin python gave api a task lint that Axle can't use: {reason}");
        assert!(error.to_string().starts_with(&start), "{error}");
    }
}

#[test]
fn warns_when_two_plugins_give_a_project_the_same_task() {
    let mut config = config(&[("packages/web/axle.toml", "")], &["packages/web"]);
    let lint = |plugin: &str, command: &str| Contributed {
        plugin: plugin.to_owned(),
        project: "web".to_owned(),
        folder: "packages/web".to_owned(),
        name: "lint".to_owned(),
        command: command.to_owned(),
        settings: serde_json::Map::new(),
    };
    config
        .add_tasks(vec![lint("eslint", "eslint ."), lint("oxlint", "oxlint")])
        .expect("the tasks are added");
    let warning = config.warnings.last().expect("a warning");
    assert_eq!(warning.code(), "task-from-two-plugins");
    assert_eq!(
        warning.to_string(),
        "the plugins eslint and oxlint both give web a lint task, so it runs oxlint's command"
    );
    assert!(
        warning
            .hint()
            .contains("such as lint = \"lint:oxlint\" under [plugins.oxlint]"),
        "{}",
        warning.hint()
    );
    config
        .add_tasks(vec![
            Contributed {
                name: "build".to_owned(),
                ..lint("rollup", "rollup -c")
            },
            Contributed {
                name: "build".to_owned(),
                ..lint("rolldown", "rolldown -c")
            },
        ])
        .expect("the tasks are added");
    let warning = config.warnings.last().expect("a warning");
    assert!(
        warning
            .hint()
            .contains("such as build = \"build:rolldown\" under [plugins.rolldown]"),
        "{}",
        warning.hint()
    );
    assert_eq!(
        config
            .task("packages/web", "lint", None)
            .command
            .map(|found| found.value),
        Some("oxlint".to_owned())
    );
}

#[test]
fn adds_to_the_global_inputs_of_a_preset() {
    let config = config(
        &[
            ("base.toml", "globalInputs = [\"tsconfig.json\"]\n"),
            (
                "axle.toml",
                "extends = [\"./base.toml\"]\nglobalInputs = [\"...\", \".nvmrc\"]\n",
            ),
        ],
        &[],
    );
    assert_eq!(
        config.global_patterns(),
        Some(vec![
            pattern(Scope::Root, "tsconfig.json", false),
            pattern(Scope::Root, ".nvmrc", false),
        ])
    );
}

#[test]
fn finds_input_sets_in_a_circle_through_a_preset() {
    let error = mistake(
        &[
            ("base.toml", "[inputs]\na = [\"b\"]\nb = [\"a\"]\n"),
            (
                "axle.toml",
                "extends = [\"./base.toml\"]\n\n[inputs]\na = [\"...\", \"src/**\"]\n",
            ),
        ],
        &[],
    );
    assert_eq!(
        error.to_string(),
        "base.toml has a mistake at line 3, column 6: input sets include each other in a circle: a → b → a"
    );
}

#[test]
fn refuses_a_command_input_that_is_empty_or_has_other_keys() {
    let empty = mistake(
        &[(
            "axle.toml",
            "[tasks.build]\ninputs = [{ command = \" \" }]\n",
        )],
        &[],
    );
    assert_eq!(
        empty.to_string(),
        "axle.toml has a mistake at line 2, column 11: the command of an input can't be empty"
    );
    let other = mistake(
        &[(
            "axle.toml",
            "[tasks.build]\ninputs = [{ run = \"node -v\" }]\n",
        )],
        &[],
    );
    assert!(
        other.to_string().contains(
            "a glob, the name of a set, or a command such as { command = \"node --version\" }"
        ),
        "{other}"
    );
}

#[test]
fn leaves_unset_keys_out_of_a_task_as_json() {
    assert_eq!(
        serde_json::to_value(axle_config::Task::default()).ok(),
        Some(serde_json::json!({}))
    );
}

#[test]
fn reads_the_proxy_routes() {
    let found = config(
        &[(
            "axle.toml",
            "[proxy]\nport = 3000\nroutes = { \"/\" = 5173, \"/api\" = \"http://127.0.0.1:4000/\" }\n",
        )],
        &[],
    );
    assert_eq!(found.proxy.port.map(|port| port.value), Some(3000));
    let routes: Vec<(String, String)> = found
        .proxy
        .routes
        .iter()
        .map(|(path, upstream)| (path.clone(), upstream.to_string()))
        .collect();
    assert_eq!(
        routes,
        [
            ("/".to_owned(), "localhost:5173".to_owned()),
            ("/api".to_owned(), "127.0.0.1:4000".to_owned())
        ]
    );
    for (routes, expected) in [
        (
            "{ \"api\" = 4000 }",
            "a route has to be a path that starts with /",
        ),
        ("{ \"/\" = 0 }", "expected the port of a dev server"),
        (
            "{ \"/\" = \"https://localhost:4000\" }",
            "expected the port of a dev server",
        ),
        (
            "{ \"/\" = \"http://localhost/app\" }",
            "expected the port of a dev server",
        ),
    ] {
        let error = mistake(
            &[("axle.toml", &format!("[proxy]\nroutes = {routes}\n"))],
            &[],
        );
        assert!(error.to_string().contains(expected), "{error}");
    }
}

#[test]
fn reads_the_ci_section_of_the_root_file_alone() {
    let dir = repo(&[("axle.toml", FULL)]);
    assert_eq!(
        read_ci(dir.path()).expect("the file is read"),
        Some(Ci {
            setup: Some("pnpm install --frozen-lockfile".to_owned()),
            prepare: vec!["rustup show".to_owned(), "corepack enable".to_owned()],
            env: BTreeMap::from([(
                "NODE_OPTIONS".to_owned(),
                "--max-old-space-size=4096".to_owned(),
            )]),
            silence: Some(Duration::from_mins(10)),
            size: Some("large".to_owned()),
            image: Some("node-24".to_owned()),
            tasks: vec!["build".to_owned(), "test".to_owned()],
            after: vec!["node publish.mjs".to_owned()],
            machines: 3,
            branches: vec!["main".to_owned(), "release/*".to_owned()],
            pull_requests: false,
            pools: vec![
                Pool {
                    name: "heavy".to_owned(),
                    machines: 2,
                    size: Some("xlarge".to_owned()),
                    image: None,
                    tasks: vec!["build".to_owned()],
                },
                Pool {
                    name: "spare".to_owned(),
                    machines: 1,
                    size: None,
                    image: None,
                    tasks: Vec::new(),
                },
            ],
        })
    );
    let short = repo(&[(
        "axle.toml",
        "extends = [\"a-preset-not-installed-yet\"]\n[ci]\ntasks = [\"build\"]\n",
    )]);
    assert_eq!(
        read_ci(short.path()).expect("presets aren't needed"),
        Some(Ci {
            setup: None,
            prepare: Vec::new(),
            env: BTreeMap::new(),
            silence: None,
            size: None,
            image: None,
            tasks: vec!["build".to_owned()],
            after: Vec::new(),
            machines: 1,
            branches: Vec::new(),
            pull_requests: true,
            pools: Vec::new(),
        })
    );
    let none = repo(&[("axle.toml", "[hooks]\nbefore = []\n")]);
    assert_eq!(read_ci(none.path()).expect("the file is read"), None);
    assert_eq!(read_ci(repo(&[]).path()).expect("no file is fine"), None);
}
