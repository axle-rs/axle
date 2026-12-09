use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::files::{join, parent};
use crate::json::Json;
use crate::lock::{self, Locked};
use crate::workspace::{self, Crate};

const PROTOCOL: &str = "1";
const WATCH: [&str; 3] = ["**/Cargo.toml", "**/Cargo.lock", "**/.gitignore"];
const DEFAULTS: [(&str, &str); 4] = [
    ("build", "build"),
    ("test", "test"),
    ("lint", "clippy"),
    ("format", "fmt"),
];
const ENV: [&str; 7] = [
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_ENCODED_RUSTDOCFLAGS",
    "RUSTUP_TOOLCHAIN",
    "CARGO_BUILD_*",
    "CARGO_PROFILE_*",
];
const PASS_THROUGH_ENV: [&str; 7] = [
    "CARGO_HOME",
    "RUSTUP_HOME",
    "CARGO_TARGET_DIR",
    "CARGO_TERM_*",
    "CARGO_NET_*",
    "CARGO_HTTP_*",
    "CARGO_REGISTRIES_*",
];
const TEST_TARGETS: [&str; 7] = [
    "--all-targets",
    "--tests",
    "--test",
    "--benches",
    "--bench",
    "--examples",
    "--example",
];

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Task {
    pub name: String,
    pub run: String,
    pub settings: BTreeMap<String, Json>,
}

impl Task {
    fn command(&self, package: &str) -> String {
        let (subcommand, rest) = self.run.split_once(' ').unwrap_or((&self.run, ""));
        format!("cargo {subcommand} -p {package} {rest}")
            .trim_end()
            .to_owned()
    }

    fn compiles_tests(&self) -> bool {
        let mut words = self.run.split_whitespace();
        words.next() != Some("build")
            || words.any(|word| TEST_TARGETS.contains(&word.split('=').next().unwrap_or_default()))
    }
}

pub(crate) fn tasks_from(settings: &Json) -> Result<Vec<Task>, String> {
    let given = match settings.get("tasks") {
        None => BTreeMap::new(),
        Some(Json::Object(given)) => given.clone(),
        Some(_) => return Err("tasks in its settings has to be a table of task names".to_owned()),
    };
    let defaults = DEFAULTS
        .iter()
        .map(|(name, run)| ((*name).to_owned(), Json::from(*run)));
    let added = given
        .iter()
        .filter(|(name, _)| !DEFAULTS.iter().any(|(default, _)| default == name))
        .map(|(name, task)| (name.clone(), task.clone()));
    let mut chosen = Vec::new();
    for (name, default) in defaults.chain(added) {
        let wrong = || {
            format!(
                "the task {name} in its settings has to be a cargo command such as \"test --all-features\", a table with one in run, or false"
            )
        };
        let (run, settings) = match given.get(&name).unwrap_or(&default) {
            Json::Bool(false) => continue,
            Json::String(run) => (run.clone(), BTreeMap::new()),
            Json::Object(table) => {
                let run = match table.get("run").unwrap_or(&default) {
                    Json::String(run) => run.clone(),
                    _ => return Err(wrong()),
                };
                let mut settings = table.clone();
                settings.remove("run");
                (run, settings)
            }
            _ => return Err(wrong()),
        };
        let run = run.trim().to_owned();
        if run.is_empty() {
            return Err(wrong());
        }
        chosen.push(Task {
            name,
            run,
            settings,
        });
    }
    Ok(chosen)
}

fn reached<'a>(
    crates: &BTreeMap<&str, &'a Crate>,
    start: impl IntoIterator<Item = &'a String>,
) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::new();
    let mut waiting: Vec<&str> = start.into_iter().map(String::as_str).collect();
    while let Some(name) = waiting.pop() {
        if let Some(found) = crates.get(name)
            && seen.insert(found.name.as_str())
        {
            waiting.extend(found.dependencies.iter().map(String::as_str));
        }
    }
    seen
}

#[derive(Debug, Clone)]
struct Found {
    name: String,
    folder: String,
    workspace: String,
    development: Vec<String>,
}

#[derive(Debug, Default)]
pub(crate) struct Plugin {
    root: PathBuf,
    tasks: Vec<Task>,
    found: BTreeMap<String, Found>,
}

impl Plugin {
    pub(crate) fn handle(&mut self, method: &str, params: &Json) -> Option<Result<Json, String>> {
        match method {
            "initialize" => Some(self.initialize(params)),
            "discover" => Some(self.discover(params)),
            "tasks" => Some(Ok(self.tasks(params))),
            "shutdown" => Some(Ok(Json::Null)),
            _ => None,
        }
    }

    fn initialize(&mut self, params: &Json) -> Result<Json, String> {
        self.root = PathBuf::from(
            params
                .get("root")
                .and_then(Json::as_str)
                .ok_or("initialize has no root")?,
        );
        self.tasks = tasks_from(params.get("settings").unwrap_or(&Json::Null))?;
        Ok(Json::object([
            ("protocol", Json::Number(PROTOCOL.to_owned())),
            ("capabilities", Json::strings(["discover", "tasks"])),
            ("watch", Json::strings(WATCH)),
        ]))
    }

    fn discover(&mut self, params: &Json) -> Result<Json, String> {
        let taken: BTreeSet<&str> = known(params).map(|(_, folder)| folder).collect();
        let crates: Vec<Crate> = workspace::crates(&self.root)?
            .into_iter()
            .filter(|found| !found.folder.is_empty() && !taken.contains(found.folder.as_str()))
            .collect();
        let by_name: BTreeMap<&str, &Crate> = crates
            .iter()
            .map(|found| (found.name.as_str(), found))
            .collect();
        let mut locks: BTreeMap<String, Vec<Locked>> = BTreeMap::new();
        let mut projects = Vec::new();
        self.found.clear();
        for found in &crates {
            let lockfile = workspace::lockfile(&found.workspace);
            let packages = locks.entry(lockfile.clone()).or_insert_with(|| {
                std::fs::read_to_string(self.root.join(&lockfile))
                    .map(|text| lock::parse(&text))
                    .unwrap_or_default()
            });
            let used = lock::used(packages, &found.name);
            let normal = reached(&by_name, &found.dependencies);
            let development = reached(&by_name, &found.development)
                .into_iter()
                .filter(|name| !normal.contains(name) && *name != found.name)
                .map(|name| by_name[name].folder.clone())
                .collect();
            self.found.insert(
                found.folder.clone(),
                Found {
                    name: found.name.clone(),
                    folder: found.folder.clone(),
                    workspace: found.workspace.clone(),
                    development,
                },
            );
            projects.push(Json::object([
                ("name", found.name.as_str().into()),
                ("folder", found.folder.as_str().into()),
                (
                    "dependencies",
                    Json::strings(
                        found
                            .dependencies
                            .iter()
                            .filter(|name| by_name.contains_key(name.as_str()))
                            .filter(|name| **name != found.name)
                            .cloned()
                            .collect::<BTreeSet<_>>(),
                    ),
                ),
                (
                    "lockfile",
                    Json::Array(
                        used.into_iter()
                            .map(|(name, version)| {
                                Json::object([("name", name.into()), ("version", version.into())])
                            })
                            .collect(),
                    ),
                ),
            ]));
        }
        let lockfiles = locks
            .keys()
            .filter(|lockfile| self.root.join(lockfile).is_file())
            .cloned();
        Ok(Json::object([
            ("projects", Json::Array(projects)),
            ("lockfiles", Json::strings(lockfiles)),
        ]))
    }

    fn tasks(&self, params: &Json) -> Json {
        let tasks = known(params)
            .filter_map(|(_, folder)| self.found.get(folder))
            .flat_map(|found| {
                self.tasks.iter().map(move |task| {
                    Json::object([
                        ("project", found.name.as_str().into()),
                        ("name", task.name.as_str().into()),
                        ("command", task.command(&found.name).into()),
                        ("settings", Json::Object(settings(found, task))),
                    ])
                })
            })
            .collect();
        Json::object([("tasks", Json::Array(tasks))])
    }
}

fn known(params: &Json) -> impl Iterator<Item = (&str, &str)> {
    params
        .get("projects")
        .map(Json::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(|project| {
            Some((
                project.get("name")?.as_str()?,
                project.get("folder")?.as_str()?,
            ))
        })
}

fn inputs(found: &Found, task: &Task) -> Vec<String> {
    let mut inputs = vec![
        "default".to_owned(),
        "^default".to_owned(),
        "!Cargo.lock".to_owned(),
    ];
    if found.workspace != found.folder {
        inputs.push(format!(
            "{{root}}/{}",
            join(&found.workspace, workspace::MANIFEST)
        ));
    }
    let mut folder = found.folder.as_str();
    while !folder.is_empty() {
        folder = parent(folder);
        inputs.push(format!("{{root}}/{}", join(folder, ".cargo/config*")));
        inputs.push(format!("{{root}}/{}", join(folder, "rust-toolchain*")));
    }
    if task.compiles_tests() {
        inputs.extend(
            found
                .development
                .iter()
                .map(|folder| format!("{{root}}/{folder}/**")),
        );
    }
    inputs
}

fn settings(found: &Found, task: &Task) -> BTreeMap<String, Json> {
    let mut settings = BTreeMap::from([
        ("inputs".to_owned(), Json::strings(inputs(found, task))),
        ("outputs".to_owned(), Json::Array(Vec::new())),
        ("env".to_owned(), Json::strings(ENV)),
        ("passThroughEnv".to_owned(), Json::strings(PASS_THROUGH_ENV)),
    ]);
    if task.name == "format" {
        settings.insert("cache".to_owned(), Json::Bool(false));
    }
    settings.extend(task.settings.clone());
    settings
}

#[cfg(test)]
mod tests {
    use super::{Plugin, tasks_from};
    use crate::json::Json;
    use crate::lock::LOCK;
    use crate::testing::Repository;

    fn manifest(name: &str, dependencies: &str) -> String {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n{dependencies}"
        )
    }

    fn repository() -> Repository {
        let repository = Repository::new(&[
            ("rust/Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
            ("rust/Cargo.lock", LOCK),
            (
                "rust/crates/api/Cargo.toml",
                &manifest(
                    "api",
                    "[dependencies]\ncore = { path = \"../core\" }\n\n[dev-dependencies]\ntesting = { path = \"../testing\" }\n",
                ),
            ),
            ("rust/crates/core/Cargo.toml", &manifest("core", "")),
            (
                "rust/crates/testing/Cargo.toml",
                &manifest(
                    "testing",
                    "[dependencies]\nhelpers = { path = \"../helpers\" }\n",
                ),
            ),
            ("rust/crates/helpers/Cargo.toml", &manifest("helpers", "")),
            ("web/Cargo.toml", &manifest("web", "")),
        ]);
        for name in ["api", "core", "testing", "helpers"] {
            repository.write(&[(&format!("rust/crates/{name}/src/lib.rs"), "")]);
        }
        repository.write(&[("web/src/lib.rs", "")]);
        repository
    }

    fn started(repository: &Repository, settings: &str) -> Plugin {
        let mut plugin = Plugin::default();
        let root = Json::from(repository.path().to_string_lossy().into_owned());
        let params = Json::parse(&format!(
            r#"{{"protocol":1,"axle":"0.0.0","root":{root},"settings":{settings}}}"#
        ))
        .expect("JSON");
        plugin
            .handle("initialize", &params)
            .expect("an answer")
            .expect("initialized");
        plugin
    }

    fn ask(plugin: &mut Plugin, method: &str, params: &str) -> Json {
        plugin
            .handle(method, &Json::parse(params).expect("JSON"))
            .expect("an answer")
            .expect("no error")
    }

    #[test]
    fn finds_crates_with_their_dependencies_and_versions() {
        let repository = repository();
        let mut plugin = started(&repository, "{}");
        let answer = ask(
            &mut plugin,
            "discover",
            r#"{"projects":[{"name":"web","folder":"web"}]}"#,
        );
        assert_eq!(
            answer.get("lockfiles").expect("lockfiles").to_string(),
            r#"["rust/Cargo.lock"]"#
        );
        let projects = answer
            .get("projects")
            .map(Json::as_array)
            .unwrap_or_default();
        let api = projects
            .iter()
            .find(|project| project.get("name").and_then(Json::as_str) == Some("api"))
            .expect("api is found");
        assert_eq!(
            api.to_string(),
            concat!(
                r#"{"dependencies":["core"],"folder":"rust/crates/api","lockfile":["#,
                r#"{"name":"serde","version":"1.0.228"},{"name":"serde","version":"1.0.229"},"#,
                r#"{"name":"tokio","version":"1.54.1"}],"name":"api"}"#
            )
        );
        assert_eq!(projects.len(), 4);
    }

    #[test]
    fn adds_build_test_lint_and_format_tasks_with_the_inputs_cargo_reads() {
        let repository = repository();
        let mut plugin = started(&repository, "{}");
        ask(&mut plugin, "discover", r#"{"projects":[]}"#);
        let answer = ask(
            &mut plugin,
            "tasks",
            r#"{"projects":[{"name":"api","folder":"rust/crates/api"},{"name":"web","folder":"web"}]}"#,
        );
        let tasks = answer.get("tasks").map(Json::as_array).unwrap_or_default();
        let shown: Vec<(String, String)> = tasks
            .iter()
            .map(|task| {
                (
                    format!(
                        "{}#{}",
                        task.get("project")
                            .and_then(Json::as_str)
                            .unwrap_or_default(),
                        task.get("name").and_then(Json::as_str).unwrap_or_default()
                    ),
                    task.get("command")
                        .and_then(Json::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("api#build".to_owned(), "cargo build -p api".to_owned()),
                ("api#test".to_owned(), "cargo test -p api".to_owned()),
                ("api#lint".to_owned(), "cargo clippy -p api".to_owned()),
                ("api#format".to_owned(), "cargo fmt -p api".to_owned()),
                ("web#build".to_owned(), "cargo build -p web".to_owned()),
                ("web#test".to_owned(), "cargo test -p web".to_owned()),
                ("web#lint".to_owned(), "cargo clippy -p web".to_owned()),
                ("web#format".to_owned(), "cargo fmt -p web".to_owned()),
            ]
        );
        let inputs = |position: usize| {
            tasks[position]
                .get("settings")
                .and_then(|settings| settings.get("inputs"))
                .expect("inputs")
                .to_string()
        };
        let common = concat!(
            r#"["default","^default","!Cargo.lock","{root}/rust/Cargo.toml","#,
            r#""{root}/rust/crates/.cargo/config*","{root}/rust/crates/rust-toolchain*","#,
            r#""{root}/rust/.cargo/config*","{root}/rust/rust-toolchain*","#,
            r#""{root}/.cargo/config*","{root}/rust-toolchain*""#
        );
        assert_eq!(inputs(0), format!("{common}]"));
        assert_eq!(
            inputs(1),
            format!(
                r#"{common},"{{root}}/rust/crates/helpers/**","{{root}}/rust/crates/testing/**"]"#
            )
        );
        assert_eq!(
            inputs(4),
            r#"["default","^default","!Cargo.lock","{root}/.cargo/config*","{root}/rust-toolchain*"]"#
        );
        let settings = tasks[0].get("settings").expect("settings");
        assert_eq!(settings.get("outputs").expect("outputs").to_string(), "[]");
        assert!(
            settings
                .get("env")
                .expect("env")
                .to_string()
                .contains("\"RUSTFLAGS\"")
        );
    }

    #[test]
    fn takes_its_tasks_from_its_settings() {
        let settings = Json::parse(
            r#"{"tasks":{"build":false,"format":false,"lint":"clippy --all-targets -- -D warnings","test":{"cache":false},"doc":{"run":"doc --no-deps","outputs":["{root}/target/doc/**"]}}}"#,
        )
        .expect("JSON");
        let tasks = tasks_from(&settings).expect("tasks");
        let shown: Vec<(String, String, String)> = tasks
            .iter()
            .map(|task| {
                (
                    task.name.clone(),
                    task.command("api"),
                    Json::Object(task.settings.clone()).to_string(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                (
                    "test".to_owned(),
                    "cargo test -p api".to_owned(),
                    r#"{"cache":false}"#.to_owned()
                ),
                (
                    "lint".to_owned(),
                    "cargo clippy -p api --all-targets -- -D warnings".to_owned(),
                    "{}".to_owned()
                ),
                (
                    "doc".to_owned(),
                    "cargo doc -p api --no-deps".to_owned(),
                    r#"{"outputs":["{root}/target/doc/**"]}"#.to_owned()
                ),
            ]
        );
        assert!(tasks[1].compiles_tests());
        assert!(!tasks_from(&Json::Null).expect("defaults")[0].compiles_tests());
    }

    #[test]
    fn refuses_settings_it_cannot_use() {
        for (settings, error) in [
            (
                r#"{"tasks":[]}"#,
                "tasks in its settings has to be a table of task names",
            ),
            (
                r#"{"tasks":{"test":3}}"#,
                "the task test in its settings has to be a cargo command",
            ),
            (
                r#"{"tasks":{"doc":{"cache":false}}}"#,
                "the task doc in its settings",
            ),
            (r#"{"tasks":{"doc":" "}}"#, "the task doc in its settings"),
        ] {
            let found = tasks_from(&Json::parse(settings).expect("JSON")).expect_err(settings);
            assert!(found.starts_with(error), "{found}");
        }
    }
}
