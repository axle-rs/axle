use std::fs;
use std::path::Path;

use axle_test_utils::{
    Server, TempDir, Terminal, axle, plugin, read, repo, stderr, stdout, tarball,
};

const ROOT: &str = r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#;
const PRINT: &str = "console.log(['printed', ...process.argv.slice(2)].join(' '))\n";
const COMPONENT: &str = "description = \"A component with a test\"\ndestination = \"packages/{{ package }}/src\"\n\n[variables.name]\npattern = \"[A-Z][A-Za-z0-9]*\"\n\n[variables.package]\nchoices = \"packages\"\n";

fn components() -> TempDir {
    repo(&[
        ("package.json", ROOT),
        ("packages/web/package.json", r#"{ "name": "web" }"#),
        (
            "axle.toml",
            "[generators.component]\npath = \"tools/component\"\n",
        ),
        ("tools/component/generator.toml", COMPONENT),
        (
            "tools/component/files/{{ kebab(name) }}.tsx",
            "export const {{ pascal(name) }} = () => <p style={{ margin: 0 }}>{{ name }}</p>\n",
        ),
    ])
}

#[test]
fn lists_every_generator_with_where_it_comes_from() {
    let dir = repo(&[
        ("package.json", ROOT),
        ("print.js", PRINT),
        (
            "axle.toml",
            &format!(
                "[generators.component]\npath = \"tools/component\"\n\n[plugins.kit]\nsource = \"{}\"\n",
                plugin("kit").display().to_string().replace('\\', "/")
            ),
        ),
        ("tools/component/generator.toml", COMPONENT),
        ("tools/component/files/a.txt", ""),
    ]);
    let output = axle!(dir.path(), &["generate"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let shown = stdout(&output);
    assert!(
        shown.starts_with("package      A new package in the workspace, ready to build                             (built in)\napp          A new app, from a framework's own tool, a copy, or empty                   (built in)\nci           A CI workflow that runs what each change affects                           (built in)\nmove         Move a package to another folder, and update the paths that point into it  (built in)\nremove       Remove a package that nothing depends on                                   (built in)\ncomponent    A component with a test                                                    (this repository)\nkit:service  A service the kit plugin runs                                              (plugin kit)\n\nOfficial plugins you can add, with their generators:\n  angular       app, component, library, service\n"),
        "{shown}"
    );
    assert!(
        shown.contains("\n  vue           app, component, composable, library\n"),
        "{shown}"
    );
    assert!(
        shown.ends_with("\n\nRun axle generate <generator> to use one. A generator of a plugin you can add, such as angular:app, adds the plugin first.\n"),
        "{shown}"
    );

    let output = axle!(dir.path(), &["generate", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let listed: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("JSON");
    let vue = listed["generators"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|generator| generator["name"] == "vue:app")
        .expect("vue:app is listed");
    assert_eq!(vue["origin"]["kind"], "notAdded");
    assert_eq!(vue["origin"]["plugin"], "vue");
    assert_eq!(vue["origin"]["official"], true);
    assert_eq!(vue["variables"], serde_json::json!([]));

    let output = axle!(dir.path(), &["generate", "kit:service", "billing"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        read(dir.path(), "services/billing/service.json"),
        "{ \"name\": \"billing\", \"tasks\": { \"build\": \"node ../../print.js billing\" } }\n"
    );
    let output = axle!(dir.path(), &["run", "build", "--filter", "billing"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("printed billing"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn writes_a_generators_files_and_never_overwrites_one() {
    let dir = components();
    let output = axle!(
        dir.path(),
        &[
            "generate",
            "component",
            "--dry-run",
            "--set",
            "package=web",
            "DatePicker"
        ]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("+++ b/packages/web/src/date-picker.tsx\n@@ -0,0 +1 @@\n+export const DatePicker = () => <p style={{ margin: 0 }}>DatePicker</p>"),
        "{}",
        stdout(&output)
    );
    assert!(!dir.path().join("packages/web/src").exists());

    let generate = [
        "generate",
        "component",
        "--set",
        "name=DatePicker",
        "--set",
        "package=web",
    ];
    let output = axle!(dir.path(), &generate);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Created packages/web/src/date-picker.tsx\n"
    );
    let written = read(dir.path(), "packages/web/src/date-picker.tsx");

    fs::write(dir.path().join("packages/web/src/date-picker.tsx"), "mine").expect("the file");
    let output = axle!(dir.path(), &generate);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("packages/web/src/date-picker.tsx is already there"),
        "{}",
        stderr(&output)
    );
    assert_eq!(read(dir.path(), "packages/web/src/date-picker.tsx"), "mine");
    assert!(written.starts_with("export const DatePicker"), "{written}");
}

#[test]
fn refuses_values_that_are_missing_or_wrong() {
    let dir = components();
    let refused = |args: &[&str]| {
        let mut all = vec!["generate"];
        all.extend_from_slice(args);
        let output = axle!(dir.path(), &all);
        assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
        stderr(&output)
    };
    let shown = refused(&["component", "Button"]);
    assert!(
        shown.contains("generator component needs a value for package"),
        "{shown}"
    );
    assert!(shown.contains("--set package=<value>"), "{shown}");
    assert!(
        refused(&["component", "button", "--set", "package=web"]).contains(
            "\"button\" can't be name for generator component: it must match [A-Z][A-Za-z0-9]*"
        )
    );
    assert!(
        refused(&["component", "Button", "--set", "package=api"])
            .contains("it must be the name of a package in the workspace")
    );
    assert!(
        refused(&["component", "Button", "--set", "colour=red"])
            .contains("generator component has no variable named colour")
    );
    assert!(
        refused(&["component", "--set", "name"])
            .contains("--set name needs a variable and its value")
    );
    assert!(
        refused(&["component", "Button", "--set", "name=Link"])
            .contains("it's given twice, as NAME and with --set")
    );
    assert!(refused(&["widget"]).contains("there's no generator named widget"));
    assert!(
        refused(&[
            "component",
            "Button",
            "--set",
            "package=web",
            "--folder",
            "../outside"
        ])
        .contains("which is outside the repository")
    );
}

#[test]
fn says_how_to_get_past_pnpms_build_scripts_without_installing() {
    let dir = repo(&[
        ("package.json", r#"{ "name": "root", "private": true }"#),
        ("pnpm-workspace.yaml", "packages:\n  - packages/*\n"),
    ]);
    let output = axle!(
        dir.path(),
        &["generate", "package", "@acme/tools", "--no-install"]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("run pnpm approve-builds to choose which run"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn creates_a_package_that_builds() {
    let dir = repo(&[
        ("package.json", ROOT),
        ("packages/web/package.json", r#"{ "name": "web" }"#),
    ]);
    let output = axle!(dir.path(), &["generate", "package", "@acme/tools"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "Created packages/tools/package.json\nCreated packages/tools/README.md\nCreated packages/tools/src/index.js\n\nInstalled the dependencies with npm.\n"
    );
    assert_eq!(
        read(dir.path(), "packages/tools/src/index.js"),
        "export const name = '@acme/tools'\n"
    );
    let output = axle!(dir.path(), &["run", "build", "--filter", "@acme/tools"]);
    assert!(output.status.success(), "{}", stderr(&output));

    let output = axle!(
        dir.path(),
        &["generate", "package", "web", "--folder", "apps/web"]
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("a package with that name is already in the workspace"),
        "{}",
        stderr(&output)
    );
    let output = axle!(dir.path(), &["generate", "package", "Tools"]);
    assert_eq!(output.status.code(), Some(1));

    let output = axle!(
        dir.path(),
        &["generate", "package", "docs", "--folder", "docs/site"]
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains(
            "\"docs/site\" can't be the folder for generator package: it isn't in a folder the workspace lists"
        ),
        "{}",
        stderr(&output)
    );
    assert!(stderr(&output).contains("such as packages/docs"));
    assert!(!dir.path().join("docs").exists());
}

#[test]
fn writes_typescript_when_the_repository_uses_it() {
    let dir = repo(&[(
        "package.json",
        r#"{ "name": "root", "private": true, "workspaces": ["apps/*", "packages/*"], "devDependencies": { "typescript": "^5.9.0" } }"#,
    )]);
    let output = axle!(dir.path(), &["generate", "package", "admin"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let manifest: serde_json::Value =
        serde_json::from_str(&read(dir.path(), "packages/admin/package.json")).expect("JSON");
    assert_eq!(manifest["scripts"]["build"], "tsc -p tsconfig.build.json");
    assert_eq!(manifest["devDependencies"]["typescript"], "^5.9.0");
    assert!(
        read(dir.path(), "packages/admin/tsconfig.build.json")
            .contains("\"exclude\": [\"src/**/*.test.*\", \"src/**/*.spec.*\"]")
    );
    assert!(read(dir.path(), "packages/admin/tsconfig.json").contains("\"rootDir\": \"src\""));
    assert!(dir.path().join("packages/admin/src/index.ts").is_file());

    let configured = repo(&[
        (
            "package.json",
            r#"{ "private": true, "workspaces": ["apps/*", "packages/*"] }"#,
        ),
        (
            "apps/web/package.json",
            r#"{ "name": "web", "devDependencies": { "@repo/eslint-config": "*", "eslint": "^10.16.0", "oxlint": "^1.96.0", "prettier": "^3.10.2", "typescript": "~6.0.3" } }"#,
        ),
        (
            "packages/eslint-config/package.json",
            r#"{ "name": "@repo/eslint-config" }"#,
        ),
        (
            "packages/oxlint-config/package.json",
            r#"{ "name": "@repo/oxlint-config" }"#,
        ),
        (
            "packages/prettier-config/package.json",
            r#"{ "name": "@repo/prettier-config" }"#,
        ),
        (
            "packages/typescript-config/package.json",
            r#"{ "name": "@repo/typescript-config" }"#,
        ),
    ]);
    let output = axle!(configured.path(), &["generate", "package", "ui"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let ui = configured.path().join("packages/ui");
    let manifest: serde_json::Value =
        serde_json::from_str(&read(&ui, "package.json")).expect("JSON");
    assert_eq!(manifest["scripts"]["lint"], "oxlint && eslint .");
    assert_eq!(
        manifest["scripts"]["format"],
        "prettier --write . --ignore-path ../../.gitignore --ignore-path .gitignore --ignore-path .prettierignore"
    );
    let development = &manifest["devDependencies"];
    assert_eq!(development["eslint"], "^10.16.0");
    assert_eq!(development["oxlint"], "^1.96.0");
    assert_eq!(development["prettier"], "^3.10.2");
    assert_eq!(development["typescript"], "~6.0.3");
    for config in ["eslint", "oxlint", "prettier", "typescript"] {
        assert_eq!(development[format!("@repo/{config}-config")], "*");
    }
    let tsconfig: serde_json::Value =
        serde_json::from_str(&read(&ui, "tsconfig.json")).expect("JSON");
    assert_eq!(tsconfig["extends"], "@repo/typescript-config/base.json");
    assert!(tsconfig["compilerOptions"].get("strict").is_none());
    assert!(read(&ui, "oxlint.config.mts").contains("import shared from '@repo/oxlint-config'"));
    assert_eq!(
        read(&ui, "eslint.config.mjs"),
        "export { default } from '@repo/eslint-config'\n"
    );
    assert_eq!(
        read(&ui, "prettier.config.mjs"),
        "export { default } from '@repo/prettier-config'\n"
    );

    let single = repo(&[("package.json", r#"{ "name": "single" }"#)]);
    let output = axle!(single.path(), &["generate", "package", "tools"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("Give one with --folder."),
        "{}",
        stderr(&output)
    );
}

fn shared_configs() -> TempDir {
    repo(&[
        (
            "package.json",
            r#"{ "private": true, "workspaces": ["apps/*", "packages/*"] }"#,
        ),
        (
            "apps/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "node build.js" }, "devDependencies": { "oxlint": "^1.96.0", "typescript": "~6.0.3" } }"#,
        ),
        ("apps/web/build.js", "console.log('built')\n"),
        (
            "apps/web/tsconfig.json",
            "{\n    // the app's own options\n    \"extends\": \"./tsconfig.app.json\",\n    \"compilerOptions\": { \"strict\": true }\n}\n",
        ),
        ("apps/web/node_modules/left/index.js", ""),
        ("apps/web/dist/index.js", ""),
        ("apps/web/.oxlintrc.json", "{}\n"),
        (
            "packages/oxlint-config/package.json",
            r#"{ "name": "@repo/oxlint-config" }"#,
        ),
        (
            "packages/typescript-config/package.json",
            r#"{ "name": "@repo/typescript-config" }"#,
        ),
    ])
}

#[test]
fn copies_an_app_and_links_it_to_the_config_packages() {
    let dir = shared_configs();
    let output = axle!(
        dir.path(),
        &["generate", "app", "admin", "--copy", "web", "--no-install"]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let admin = dir.path().join("apps/admin");
    let manifest: serde_json::Value =
        serde_json::from_str(&read(&admin, "package.json")).expect("JSON");
    assert_eq!(manifest["name"], "admin");
    assert_eq!(manifest["scripts"]["build"], "node build.js");
    assert_eq!(manifest["scripts"]["lint"], "oxlint");
    assert!(manifest["devDependencies"]["@repo/oxlint-config"].is_null());
    assert_eq!(manifest["devDependencies"]["@repo/typescript-config"], "*");
    assert!(admin.join("build.js").is_file());
    assert!(!admin.join("node_modules").exists());
    assert!(!admin.join("dist").exists());
    assert!(!admin.join("oxlint.config.mts").exists());
    assert!(
        stdout(&output).contains("Kept apps/admin/.oxlintrc.json from the framework"),
        "{}",
        stdout(&output)
    );
    let tsconfig = read(&admin, "tsconfig.json");
    assert!(tsconfig.contains("// the app's own options"), "{tsconfig}");
    assert!(
        tsconfig.contains("\"@repo/typescript-config/base.json\""),
        "{tsconfig}"
    );
    assert!(tsconfig.contains("\"./tsconfig.app.json\""), "{tsconfig}");
    assert!(
        stdout(&output).contains("Run npm install"),
        "{}",
        stdout(&output)
    );

    let output = axle!(
        dir.path(),
        &["generate", "app", "shop", "--copy", "apps/web"]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(dir.path().join("apps/shop/build.js").is_file());

    let output = axle!(dir.path(), &["generate", "app", "admin", "--copy", "web"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("apps/admin is already there"),
        "{}",
        stderr(&output)
    );

    let output = axle!(
        dir.path(),
        &["generate", "app", "blog", "--copy", "nothing-here"]
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("no package named nothing-here"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn says_which_tool_would_create_an_app() {
    let dir = shared_configs();
    let output = axle!(
        dir.path(),
        &["generate", "app", "site", "--with", "react", "--dry-run"]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains(
            "npx --yes create-vite@latest site --template react-ts --no-interactive in apps"
        ),
        "{}",
        stdout(&output)
    );
    assert!(!dir.path().join("apps/site").exists());

    let output = axle!(dir.path(), &["generate", "app", "site", "--with", "rails"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("doesn't know a framework named rails"));

    let output = axle!(
        dir.path(),
        &["generate", "package", "kit", "--with", "react"]
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("axle generate package doesn't know a framework named react"));

    let output = axle!(
        dir.path(),
        &[
            "generate",
            "package",
            "kit",
            "--with",
            "library",
            "--dry-run"
        ]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Would copy the library template into packages/kit"),
        "{}",
        stdout(&output)
    );

    let output = axle!(dir.path(), &["generate", "ci", "--with", "react"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("--with and --copy are for generators app and package"));

    let output = axle!(dir.path(), &["generate", "app", "plain"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(dir.path().join("apps/plain/package.json").is_file());
}

fn on_branch(dir: &TempDir, branch: &str) {
    let status = std::process::Command::new("git")
        .args(["init", "--quiet", &format!("--initial-branch={branch}")])
        .current_dir(dir.path())
        .status()
        .expect("git");
    assert!(status.success());
}

fn ci_repository() -> TempDir {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "packageManager": "pnpm@10.0.0", "devDependencies": { "@axle-rs/axle": "^0.1.0" } }"#,
        ),
        ("pnpm-workspace.yaml", "packages:\n  - packages/*\n"),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "echo", "test": "echo" } }"#,
        ),
        (
            "axle.toml",
            "[cache.remote]\nurl = \"https://cache.example.com\"\nsignature = true\n",
        ),
    ]);
    on_branch(&dir, "main");
    dir
}

#[test]
fn sets_up_the_languages_the_plugins_build_in_ci() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "packageManager": "pnpm@10.0.0" }"#,
        ),
        ("pnpm-workspace.yaml", "packages:\n  - packages/*\n"),
        (
            "axle.toml",
            "[plugins.go]\nsource = \"tools/go\"\n\n[plugins.gradle]\nsource = \"tools/gradle\"\n\n[plugins.dotnet]\nsource = \"tools/dotnet\"\n",
        ),
        (
            "tools/dotnet/axle-plugin.toml",
            "name = \"dotnet\"\nprotocol = 1\ngenerators = \"generators\"\n",
        ),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "echo", "typecheck": "echo" } }"#,
        ),
        (
            "tools/go/axle-plugin.toml",
            "name = \"go\"\nprotocol = 1\ngenerators = \"generators\"\n",
        ),
        (
            "tools/gradle/axle-plugin.toml",
            "name = \"gradle\"\nprotocol = 1\ngenerators = \"generators\"\n",
        ),
    ]);
    on_branch(&dir, "main");
    let github = axle!(dir.path(), &["generate", "ci", "--set", "provider=github"]);
    assert!(github.status.success(), "{}", stderr(&github));
    let workflow = read(dir.path(), ".github/workflows/axle.yml");
    assert!(workflow.contains("uses: actions/setup-go@v7"), "{workflow}");
    assert!(workflow.contains("dotnet-version: 11.0.x"), "{workflow}");
    assert!(
        workflow.contains("axle run build typecheck --affected"),
        "{workflow}"
    );
    assert!(
        workflow.contains("uses: gradle/actions/setup-gradle@v6"),
        "{workflow}"
    );
    let gitlab = axle!(dir.path(), &["generate", "ci", "--set", "provider=gitlab"]);
    assert!(gitlab.status.success(), "{}", stderr(&gitlab));
    assert!(read(dir.path(), ".gitlab-ci.yml").contains("https://go.dev/dl/"));
    assert!(
        read(dir.path(), ".gitlab-ci.yml")
            .contains("dotnet-install.sh | bash -s -- --channel 11.0")
    );
    assert!(
        stdout(&gitlab).contains("Commit each Gradle project's wrapper"),
        "{}",
        stdout(&gitlab)
    );
}

#[test]
fn writes_a_ci_workflow_for_each_provider() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/ci");
    let providers = [
        ("github", ".github/workflows/axle.yml"),
        ("gitlab", ".gitlab-ci.yml"),
        ("bitbucket", "bitbucket-pipelines.yml"),
    ];
    for ((provider, file), (jobs, fixture)) in providers
        .into_iter()
        .flat_map(|provider| [(provider, ("1", "")), (provider, ("3", "-sharded"))])
    {
        let dir = ci_repository();
        let output = axle!(
            dir.path(),
            &[
                "generate",
                "ci",
                "--set",
                &format!("provider={provider}"),
                "--set",
                &format!("jobs={jobs}")
            ]
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(
            stdout(&output).contains(&format!("Commit {file} to start using it.")),
            "{}",
            stdout(&output)
        );
        let written = read(dir.path(), file);
        let stored = fs::read_to_string(fixtures.join(format!("{provider}{fixture}.yml")))
            .expect("the stored workflow")
            .replace("\r\n", "\n");
        assert_eq!(written, stored, "{provider} with {jobs} jobs");
        serde_saphyr::from_str::<serde_json::Value>(&written)
            .unwrap_or_else(|error| panic!("{provider} isn't YAML: {error}"));
    }
}

#[test]
fn runs_ci_on_pushes_to_the_repositorys_branch() {
    for (provider, file, line) in [
        (
            "github",
            ".github/workflows/axle.yml",
            "    branches: [trunk]\n",
        ),
        (
            "bitbucket",
            "bitbucket-pipelines.yml",
            "  branches:\n    trunk:\n",
        ),
    ] {
        let dir = ci_repository();
        fs::remove_dir_all(dir.path().join(".git")).expect("removed");
        on_branch(&dir, "trunk");
        let output = axle!(
            dir.path(),
            &["generate", "ci", "--set", &format!("provider={provider}")]
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(read(dir.path(), file).contains(line), "{provider}");
    }
}

#[test]
fn installs_nub_and_aube_in_ci() {
    for (manager, setup, install, axle) in [
        (
            "aube@2.11.3",
            "npm install --global --ignore-scripts=false @endevco/aube",
            "aube ci",
            "aube exec axle",
        ),
        (
            "nub@0.11.4",
            "npm install --global @nubjs/nub",
            "nub ci",
            "nubx axle",
        ),
    ] {
        let dir = repo(&[(
            "package.json",
            &format!(
                r#"{{ "name": "root", "private": true, "packageManager": "{manager}", "devDependencies": {{ "@axle-rs/axle": "^0.1.0" }}, "scripts": {{ "build": "echo" }} }}"#
            ),
        )]);
        for (provider, file) in [
            ("github", ".github/workflows/axle.yml"),
            ("gitlab", ".gitlab-ci.yml"),
        ] {
            let output = axle!(
                dir.path(),
                &["generate", "ci", "--set", &format!("provider={provider}")]
            );
            assert!(output.status.success(), "{}", stderr(&output));
            let written = read(dir.path(), file);
            for expected in [setup, install, axle] {
                assert!(
                    written.contains(expected),
                    "{manager} {provider}: {written}"
                );
            }
            fs::remove_file(dir.path().join(file)).expect("the workflow is removable");
        }
    }
}

#[test]
fn installs_axle_in_ci_when_the_repository_doesnt() {
    let dir = repo(&[
        ("package.json", ROOT),
        ("package-lock.json", "{}"),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "lint": "echo" } }"#,
        ),
    ]);
    let output = axle!(dir.path(), &["generate", "ci", "--set", "provider=gitlab"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let written = read(dir.path(), ".gitlab-ci.yml");
    assert!(
        written.contains("    - npm ci\n    - npm install --global @axle-rs/axle\n"),
        "{written}"
    );
    assert!(
        written.contains("then axle run lint; else axle run lint --affected; fi\n"),
        "{written}"
    );
    assert!(!stdout(&output).contains("Add "), "{}", stdout(&output));

    let output = axle!(
        dir.path(),
        &[
            "generate",
            "ci",
            "--set",
            "provider=github",
            "--set",
            "tasks=build; rm"
        ]
    );
    assert_eq!(output.status.code(), Some(1));
    let output = axle!(dir.path(), &["generate", "ci", "--set", "provider=jenkins"]);
    assert!(
        stderr(&output).contains("jenkins isn't one of github, gitlab, bitbucket"),
        "{}",
        stderr(&output)
    );
}

#[cfg(unix)]
#[test]
fn never_writes_through_a_link_out_of_the_repository() {
    let dir = components();
    let elsewhere = repo(&[]);
    std::os::unix::fs::symlink(elsewhere.path(), dir.path().join("packages/web/src"))
        .expect("the link");
    let output = axle!(
        dir.path(),
        &["generate", "component", "--set", "package=web", "Button"]
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("a link takes it outside the repository or into .git"),
        "{}",
        stderr(&output)
    );
    assert_eq!(
        fs::read_dir(elsewhere.path()).expect("the folder").count(),
        0
    );
}

#[test]
fn asks_where_the_package_goes() {
    let dir = repo(&[("package.json", ROOT)]);
    let terminal = Terminal::start(
        env!("CARGO_BIN_EXE_axle"),
        dir.path(),
        &["generate", "package", "ui"],
        &[],
    );
    let _ = terminal.wait_for("What kind of package?");
    terminal.press("\x1b[B\r");
    let _ = terminal.wait_for("Where should it go? packages/ui");
    terminal.press("packages/shared-ui\r");
    let finished = terminal.finish();
    assert_eq!(finished.code, 0, "{}", finished.screen);
    assert!(
        finished
            .screen
            .contains("Where should it go? packages/shared-ui"),
        "{}",
        finished.screen
    );
    assert!(dir.path().join("packages/shared-ui/package.json").is_file());
    assert!(!dir.path().join("packages/ui").exists());
}

#[test]
fn shares_a_frameworks_settings_from_the_config_packages() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "private": true, "workspaces": ["apps/*", "packages/*"] }"#,
        ),
        (".gitignore", "node_modules/\n.axle/\n"),
        (
            "apps/site/package.json",
            r#"{ "name": "site", "devDependencies": { "@sveltejs/kit": "^2.0.0" } }"#,
        ),
        (
            "apps/site/.gitignore",
            "# Output\nnode_modules\n/.svelte-kit\n/build\n.env.*\n!.env.example\n",
        ),
        ("apps/plain/package.json", r#"{ "name": "plain" }"#),
        (
            "packages/eslint-config/package.json",
            r#"{ "name": "@repo/eslint-config", "exports": { ".": "./base.mjs" } }"#,
        ),
        (
            "packages/oxlint-config/package.json",
            r#"{ "name": "@repo/oxlint-config", "exports": { ".": { "types": "./index.d.mts", "default": "./index.mjs" } } }"#,
        ),
    ]);
    for (name, source) in [("kit", "site"), ("other", "plain")] {
        let output = axle!(dir.path(), &["generate", "app", name, "--copy", source]);
        assert!(output.status.success(), "{}", stderr(&output));
    }
    let kit = dir.path().join("apps/kit");
    assert_eq!(
        read(&kit, "eslint.config.mjs"),
        "export { default } from '@repo/eslint-config/svelte-kit'\n"
    );
    assert!(read(&kit, "oxlint.config.mts").contains("from '@repo/oxlint-config/svelte-kit'"));
    assert!(!kit.join(".gitignore").exists());

    let eslint = dir.path().join("packages/eslint-config");
    assert_eq!(
        read(&eslint, "svelte-kit.mjs"),
        "import { defineConfig, globalIgnores } from 'eslint/config'\nimport base from '@repo/eslint-config'\n\nexport default defineConfig([\n    base,\n    globalIgnores(['.svelte-kit/']),\n])\n"
    );
    let manifest: serde_json::Value =
        serde_json::from_str(&read(&eslint, "package.json")).expect("JSON");
    assert_eq!(manifest["exports"]["./svelte-kit"], "./svelte-kit.mjs");
    let oxlint = dir.path().join("packages/oxlint-config");
    assert!(read(&oxlint, "svelte-kit.mjs").contains("'unicorn/no-empty-file': 'off',"));
    let manifest: serde_json::Value =
        serde_json::from_str(&read(&oxlint, "package.json")).expect("JSON");
    assert_eq!(
        manifest["exports"]["./svelte-kit"],
        serde_json::json!({ "types": "./index.d.mts", "default": "./svelte-kit.mjs" })
    );

    assert_eq!(
        read(dir.path(), ".gitignore"),
        "node_modules/\n.axle/\n\n/apps/kit/.svelte-kit\n/apps/kit/build\n.env.*\n!.env.example\n"
    );

    let other = dir.path().join("apps/other");
    assert_eq!(
        read(&other, "eslint.config.mjs"),
        "export { default } from '@repo/eslint-config'\n"
    );
    assert!(read(&other, "oxlint.config.mts").contains("from '@repo/oxlint-config'\n"));
}

fn moving() -> TempDir {
    repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*", "libs/*", "apps/*"] }"#,
        ),
        ("tsconfig.base.json", "{}\n"),
        (
            "tsconfig.json",
            "{\n  \"files\": [],\n  \"compilerOptions\": { \"paths\": { \"@acme/ui\": [\"packages/ui/src/index.ts\"] } },\n  \"references\": [{ \"path\": \"./packages/ui\" }, { \"path\": \"./apps/web\" }]\n}\n",
        ),
        (
            "packages/ui/package.json",
            r#"{ "name": "@acme/ui", "version": "0.0.0" }"#,
        ),
        (
            "packages/ui/tsconfig.json",
            "{ \"extends\": \"../../tsconfig.base.json\", \"include\": [\"src\"] }\n",
        ),
        ("packages/ui/src/index.ts", "export const ui = 1\n"),
        (
            "apps/web/package.json",
            r#"{ "name": "web", "dependencies": { "@acme/ui": "*" } }"#,
        ),
        (
            "apps/web/tsconfig.json",
            "{ \"references\": [{ \"path\": \"../../packages/ui\" }] }\n",
        ),
        (
            "apps/web/src/main.ts",
            "import { ui } from '../../../packages/ui/src/index.ts'\nimport './local.ts'\nconsole.log(ui)\n",
        ),
        ("apps/web/src/local.ts", "export {}\n"),
        (
            "axle.toml",
            "globalInputs = [\"packages/ui/schema.graphql\"]\n",
        ),
    ])
}

#[test]
fn moves_a_package_and_the_paths_that_point_into_it() {
    let dir = moving();
    let output = axle!(
        dir.path(),
        &[
            "generate",
            "move",
            "@acme/ui",
            "--folder",
            "libs/ui",
            "--dry-run"
        ]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("Would move packages/ui to libs/ui"));
    assert!(dir.path().join("packages/ui/package.json").is_file());

    let output = axle!(
        dir.path(),
        &["generate", "move", "@acme/ui", "--folder", "libs/ui"]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!dir.path().join("packages/ui").exists());
    assert_eq!(
        read(dir.path(), "libs/ui/src/index.ts"),
        "export const ui = 1\n"
    );
    assert_eq!(
        read(dir.path(), "tsconfig.json"),
        "{\n  \"files\": [],\n  \"compilerOptions\": { \"paths\": { \"@acme/ui\": [\"libs/ui/src/index.ts\"] } },\n  \"references\": [{ \"path\": \"./libs/ui\" }, { \"path\": \"./apps/web\" }]\n}\n"
    );
    assert_eq!(
        read(dir.path(), "apps/web/tsconfig.json"),
        "{ \"references\": [{ \"path\": \"../../libs/ui\" }] }\n"
    );
    assert_eq!(
        read(dir.path(), "apps/web/src/main.ts"),
        "import { ui } from '../../../libs/ui/src/index.ts'\nimport './local.ts'\nconsole.log(ui)\n"
    );
    assert_eq!(
        read(dir.path(), "libs/ui/tsconfig.json"),
        "{ \"extends\": \"../../tsconfig.base.json\", \"include\": [\"src\"] }\n"
    );
    assert_eq!(
        read(dir.path(), "axle.toml"),
        "globalInputs = [\"libs/ui/schema.graphql\"]\n"
    );

    let output = axle!(
        dir.path(),
        &["generate", "move", "web", "--folder", "elsewhere/web"]
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("it isn't in a folder the workspace lists"));
    assert!(stderr(&output).contains("Give another folder with --folder <folder>."));
}

#[test]
fn moves_the_paths_in_cargo_and_go_manifests() {
    let dir = moving();
    fs::write(
        dir.path().join("apps/web/Cargo.toml"),
        "[dependencies]\nui = { path = \"../../packages/ui\", version = \"1.0\" }\n",
    )
    .expect("written");
    fs::write(
        dir.path().join("apps/web/go.mod"),
        "module web\n\nrequire ui v0.0.0\n\nreplace ui => ../../packages/ui\n",
    )
    .expect("written");
    let output = axle!(
        dir.path(),
        &["generate", "move", "@acme/ui", "--folder", "libs/ui"]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        read(dir.path(), "apps/web/Cargo.toml"),
        "[dependencies]\nui = { path = \"../../libs/ui\", version = \"1.0\" }\n"
    );
    assert_eq!(
        read(dir.path(), "apps/web/go.mod"),
        "module web\n\nrequire ui v0.0.0\n\nreplace ui => ../../libs/ui\n"
    );
}

#[test]
fn removes_a_package_only_when_nothing_depends_on_it() {
    let dir = moving();
    let output = axle!(dir.path(), &["generate", "remove", "@acme/ui"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("can't remove @acme/ui: web depends on it"),
        "{}",
        stderr(&output)
    );
    assert!(dir.path().join("packages/ui").is_dir());

    let output = axle!(dir.path(), &["generate", "remove", "web"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!dir.path().join("apps/web").exists());
    assert_eq!(
        read(dir.path(), "tsconfig.json"),
        "{\n  \"files\": [],\n  \"compilerOptions\": { \"paths\": { \"@acme/ui\": [\"packages/ui/src/index.ts\"] } },\n  \"references\": [{ \"path\": \"./packages/ui\" }]\n}\n"
    );

    let output = axle!(dir.path(), &["generate", "remove", "@acme/ui"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!dir.path().join("packages/ui").exists());
    assert_eq!(
        read(dir.path(), "tsconfig.json"),
        "{\n  \"files\": [],\n  \"compilerOptions\": { \"paths\": {} },\n  \"references\": []\n}\n"
    );
    assert!(stdout(&output).contains("axle.toml still mentions @acme/ui"));
}

#[test]
fn keeps_only_the_linter_the_repository_uses_in_a_template_starter() {
    let templates = repo(&[
        (
            "library/packages/lib/package.json",
            r#"{ "name": "lib", "scripts": { "lint": "oxlint && eslint ." }, "devDependencies": { "@repo/eslint-config": "workspace:*", "@repo/oxlint-config": "workspace:*", "eslint": "^10.0.0", "oxlint": "^1.0.0" } }"#,
        ),
        (
            "library/packages/lib/eslint.config.mjs",
            "export default []\n",
        ),
        (
            "library/packages/lib/oxlint.config.mts",
            "import shared from '@repo/oxlint-config'\n\nexport default { extends: [shared] }\n",
        ),
        (
            "library/packages/lib/src/index.ts",
            "export const one = 1\n",
        ),
    ]);
    let dir = repo(&[
        ("package.json", ROOT),
        (
            "packages/oxlint-config/package.json",
            r#"{ "name": "@repo/oxlint-config", "private": true }"#,
        ),
    ]);
    let folder = templates.path().to_str().expect("a UTF-8 path");
    let output = axle!(
        dir.path(),
        &["generate", "package", "kit", "--with", "library"],
        &[("AXLE_TEMPLATES", folder)]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let kit = dir.path().join("packages/kit");
    assert!(kit.join("oxlint.config.mts").is_file());
    assert!(!kit.join("eslint.config.mjs").exists());
    let manifest = read(dir.path(), "packages/kit/package.json");
    assert!(!manifest.contains("eslint"), "{manifest}");
    assert!(manifest.contains(r#""lint": "oxlint""#), "{manifest}");
    assert!(!stdout(&output).contains("Kept"), "{}", stdout(&output));
}

fn kit() -> TempDir {
    repo(&[
        (
            "package.json",
            r#"{ "private": true, "workspaces": ["apps/*", "packages/*"] }"#,
        ),
        (
            "packages/typescript-config/package.json",
            r#"{ "name": "@repo/typescript-config" }"#,
        ),
        (
            "apps/web/package.json",
            "{\n    \"name\": \"web\",\n    \"scripts\": { \"dev\": \"vite\" },\n    \"devDependencies\": { \"typescript\": \"^6.0.0\", \"zod\": \"^4.0.0\" }\n}\n",
        ),
        ("apps/web/.gitignore", "node_modules/\ndist/"),
        ("axle.toml", "[plugins.kit]\nsource = \"tools/kit\"\n"),
        (
            "tools/kit/axle-plugin.toml",
            "name = \"kit\"\ntitle = \"The Kit\"\nprotocol = 1\ngenerators = \"generators\"\n",
        ),
        (
            "tools/kit/generators/app/generator.toml",
            "description = \"A kit app\"\ncreates = \"app\"\n\n[variables.name]\n\n[variables.framework]\nchoices = [\"vite\", \"next\"]\ntitles = { next = \"Next.js\" }\ndefault = \"vite\"\n",
        ),
        (
            "tools/kit/generators/app/generator.mjs",
            "export default ({ variables }) => ({\n    'package.json': JSON.stringify({ name: variables.name, scripts: { dev: variables.framework } }) + '\\n',\n    'tsconfig.json': '{ \"compilerOptions\": {} }\\n',\n})\n",
        ),
        (
            "tools/kit/generators/setup/generator.toml",
            "description = \"Tests for a package\"\n\n[variables.package]\nchoices = \"packages\"\n",
        ),
        (
            "tools/kit/generators/setup/generator.mjs",
            "export default ({ variables, projects }) => {\n    const project = projects.find((each) => each.name === variables.package)\n    return { [project.path + '/package.json']: { json: { scripts: { dev: 'other', test: 'vitest' }, devDependencies: { typescript: '^5.0.0', vitest: '^4.0.0' } } } }\n}\n",
        ),
        (
            "tools/kit/generators/lint/generator.toml",
            "description = \"Linting for a package\"\ndestination = \"{{ folder(package) }}\"\nconflicts = [\".oxlintrc.json\", \"oxlint.config.ts\"]\n\n[variables.package]\nchoices = \"packages\"\n",
        ),
        ("tools/kit/generators/lint/files/.oxlintrc.json", "{}\n"),
        (
            "tools/kit/generators/validate/generator.toml",
            "description = \"Validation for a package\"\ndestination = \"{{ folder(package) }}\"\nconflictingDependencies = [\"zod\"]\n\n[variables.package]\nchoices = \"packages\"\n",
        ),
        ("tools/kit/generators/validate/files/schema.json", "{}\n"),
        (
            "tools/kit/generators/config/generator.toml",
            "description = \"A config file\"\n",
        ),
        (
            "tools/kit/generators/config/generator.mjs",
            "export default () => ({\n    'config.json': {\n        json: {\n            include: ['src', 'test'],\n            exclude: [],\n            paths: ['packages/first-package-name', 'packages/second-package-name', 'packages/third-package-name'],\n            rules: [{ name: 'a' }],\n            options: {},\n        },\n    },\n    'tools/config/package.json': { json: { name: 'config', files: ['dist'] } },\n})\n",
        ),
        (
            "tools/kit/generators/deps/generator.toml",
            "description = \"Lists a package's dependencies\"\n",
        ),
        (
            "tools/kit/generators/deps/generator.mjs",
            "export default ({ projects }) => ({ 'deps.txt': projects.map((each) => `${each.name}: ${each.dependencies.join(' ')}`).join('\\n') + '\\n' })\n",
        ),
        (
            "tools/kit/generators/ignore/generator.toml",
            "description = \"Ignores a tool's output\"\ndestination = \"{{ folder(package) }}\"\n\n[variables.package]\nchoices = \"packages\"\n",
        ),
        (
            "tools/kit/generators/ignore/generator.mjs",
            "export default () => ({ '.gitignore': 'dist/\\nreport/\\n' })\n",
        ),
    ])
}

#[test]
fn gives_a_script_each_packages_dependencies() {
    let dir = kit();
    let output = axle!(dir.path(), &["generate", "kit:deps"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        read(dir.path(), "deps.txt").contains("web: typescript zod\n"),
        "{}",
        read(dir.path(), "deps.txt")
    );
}

#[test]
fn adds_the_missing_lines_to_a_gitignore_that_is_there() {
    let dir = kit();
    let web = dir.path().join("apps/web");
    let output = axle!(
        dir.path(),
        &["generate", "kit:ignore", "--set", "package=web"]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(read(&web, ".gitignore"), "node_modules/\ndist/\nreport/\n");

    let output = axle!(
        dir.path(),
        &["generate", "kit:ignore", "--set", "package=web"]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(read(&web, ".gitignore"), "node_modules/\ndist/\nreport/\n");
}

#[test]
fn writes_a_new_json_file_the_way_formatters_lay_it_out() {
    let dir = kit();
    let output = axle!(dir.path(), &["generate", "kit:config"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        read(dir.path(), "config.json"),
        "{\n    \"include\": [\"src\", \"test\"],\n    \"exclude\": [],\n    \"paths\": [\n        \"packages/first-package-name\",\n        \"packages/second-package-name\",\n        \"packages/third-package-name\"\n    ],\n    \"rules\": [\n        {\n            \"name\": \"a\"\n        }\n    ],\n    \"options\": {}\n}\n"
    );
    assert_eq!(
        read(dir.path(), "tools/config/package.json"),
        "{\n    \"name\": \"config\",\n    \"files\": [\n        \"dist\"\n    ]\n}\n"
    );
}

#[test]
fn creates_a_project_from_a_plugin_and_links_it() {
    let dir = kit();
    let output = axle!(
        dir.path(),
        &[
            "generate",
            "kit:app",
            "admin",
            "--set",
            "framework=next",
            "--dry-run"
        ]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Would link apps/admin to the config packages."),
        "{}",
        stdout(&output)
    );
    assert!(
        stdout(&output).contains("+  \"extends\": \"@repo/typescript-config/base.json\""),
        "{}",
        stdout(&output)
    );
    assert!(!dir.path().join("apps/admin").exists());
    let arguments = [
        "generate",
        "kit:app",
        "admin",
        "--set",
        "framework=next",
        "--json",
    ];
    let rehearsed = axle!(dir.path(), &[&arguments[..], &["--dry-run"]].concat());
    let rehearsed: serde_json::Value = serde_json::from_str(&stdout(&rehearsed)).expect("JSON");
    assert!(!dir.path().join("apps/admin").exists());
    let written = axle!(dir.path(), &arguments);
    let written: serde_json::Value = serde_json::from_str(&stdout(&written)).expect("JSON");
    assert_eq!(rehearsed["changes"], written["changes"]);
    for change in written["changes"].as_array().expect("changes") {
        let file = change["file"].as_str().expect("file");
        assert_eq!(
            Some(read(dir.path(), file).as_str()),
            change["contents"].as_str(),
            "{file}"
        );
    }
    fs::remove_dir_all(dir.path().join("apps/admin")).expect("removed");

    let output = axle!(
        dir.path(),
        &[
            "generate",
            "kit:app",
            "admin",
            "--set",
            "framework=next",
            "--no-install"
        ]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let admin = dir.path().join("apps/admin");
    let manifest: serde_json::Value =
        serde_json::from_str(&read(&admin, "package.json")).expect("JSON");
    assert_eq!(manifest["name"], "admin");
    assert_eq!(manifest["scripts"]["dev"], "next");
    assert!(
        read(&admin, "tsconfig.json").contains("\"@repo/typescript-config/base.json\""),
        "{}",
        read(&admin, "tsconfig.json")
    );
    assert!(
        stdout(&output).contains("Run npm install"),
        "{}",
        stdout(&output)
    );

    let output = axle!(dir.path(), &["generate", "kit:app", "web"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("a package with that name is already in the workspace"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn stops_when_a_package_already_has_the_tool() {
    let dir = kit();
    let output = axle!(
        dir.path(),
        &["generate", "kit:lint", "--set", "package=web"]
    );
    assert!(output.status.success(), "{}", stderr(&output));

    let output = axle!(
        dir.path(),
        &["generate", "kit:lint", "--set", "package=web", "--dry-run"]
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "error: apps/web already has .oxlintrc.json, so generator kit:lint would clash with it\nhint: Keep what apps/web has, or delete .oxlintrc.json first and run the generator again. Nothing was written.\n"
    );
}

#[test]
fn stops_when_a_package_depends_on_a_tool_for_the_same_job() {
    let dir = kit();
    let output = axle!(
        dir.path(),
        &["generate", "kit:validate", "--set", "package=web"]
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "error: apps/web already uses zod, so generator kit:validate would clash with it\nhint: Keep what apps/web has, or take zod out of its package.json first and run the generator again. Nothing was written.\n"
    );
    assert!(!dir.path().join("apps/web/schema.json").exists());
}

#[test]
fn hands_an_app_to_a_plugin_generator() {
    let dir = kit();
    let output = axle!(
        dir.path(),
        &["generate", "app", "shop", "--with", "kit:app"]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        read(&dir.path().join("apps/shop"), "package.json").contains("\"dev\":\"vite\""),
        "{}",
        read(&dir.path().join("apps/shop"), "package.json")
    );

    let output = axle!(
        dir.path(),
        &["generate", "package", "kit", "--with", "kit:app"]
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains(
            "axle generate package can't start from kit:app, which isn't a plugin generator that creates a package"
        ),
        "{}",
        stderr(&output)
    );

    let output = axle!(dir.path(), &["generate", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let listed: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("JSON");
    let generators = listed["generators"].as_array().expect("generators");
    let app = generators
        .iter()
        .find(|generator| generator["name"] == "app")
        .expect("app");
    assert!(
        app["starters"]
            .as_array()
            .expect("starters")
            .iter()
            .any(|starter| starter["name"] == "kit:app" && starter["generator"] == true)
    );
    let kit = generators
        .iter()
        .find(|generator| generator["name"] == "kit:app")
        .expect("kit:app");
    assert_eq!(kit["creates"], "app");
    assert_eq!(kit["origin"]["title"], "The Kit");
    assert_eq!(kit["variables"][1]["titles"]["next"], "Next.js");
}

#[test]
fn adds_to_a_json_file_without_changing_what_is_there() {
    let dir = kit();
    let output = axle!(
        dir.path(),
        &["generate", "kit:setup", "--set", "package=web", "--dry-run"]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("+        \"test\": \"vitest\""),
        "{}",
        stdout(&output)
    );

    let output = axle!(
        dir.path(),
        &["generate", "kit:setup", "--set", "package=web"]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let manifest: serde_json::Value =
        serde_json::from_str(&read(&dir.path().join("apps/web"), "package.json")).expect("JSON");
    assert_eq!(manifest["scripts"]["dev"], "vite");
    assert_eq!(manifest["scripts"]["test"], "vitest");
    assert_eq!(manifest["devDependencies"]["vitest"], "^4.0.0");
    let text = read(&dir.path().join("apps/web"), "package.json");
    assert!(text.find("\"vitest\":") < text.find("\"zod\":"), "{text}");

    let output = axle!(
        dir.path(),
        &["generate", "kit:setup", "--set", "package=web"]
    );
    assert!(output.status.success(), "{}", stderr(&output));

    fs::create_dir_all(dir.path().join("packages/lib")).expect("a folder");
    fs::write(
        dir.path().join("packages/lib/package.json"),
        "{ \"name\": \"lib\" }\n",
    )
    .expect("written");
    let output = axle!(
        dir.path(),
        &[
            "generate",
            "kit:setup",
            "--set",
            "package=lib",
            "--no-install"
        ]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let config: serde_json::Value =
        serde_json::from_str(&read(&dir.path().join("packages/lib"), "package.json"))
            .expect("JSON");
    assert_eq!(config["devDependencies"]["typescript"], "^6.0.0");
    assert_eq!(config["devDependencies"]["vitest"], "^4.0.0");
}

fn registry_with_vue() -> (TempDir, Server, TempDir) {
    let packed = repo(&[
        (
            "axle-plugin.toml",
            "name = \"vue\"\nprotocol = 1\ngenerators = \"generators\"\n",
        ),
        (
            "generators/app/generator.toml",
            "description = \"A Vue app\"\ncreates = \"app\"\n\n[variables.name]\n",
        ),
        (
            "generators/app/generator.mjs",
            "export default ({ variables }) => ({ 'package.json': JSON.stringify({ name: variables.name }) + '\\n' })\n",
        ),
    ]);
    let server = Server::start(vec![(
        "/vue.tgz".to_owned(),
        tarball(packed.path(), "package"),
    )]);
    server.add(
        "/@axle-rs%2fplugin-vue/latest",
        format!(
            r#"{{ "version": "1.0.0", "dist": {{ "tarball": "{}/vue.tgz" }} }}"#,
            server.url
        )
        .into_bytes(),
    );
    let dir = repo(&[
        (
            "package.json",
            r#"{ "private": true, "workspaces": ["apps/*"] }"#,
        ),
        ("axle.toml", ""),
    ]);
    (dir, server, TempDir::new().expect("a folder for the store"))
}

#[test]
fn adds_an_official_plugin_before_running_its_generator() {
    let (dir, server, store) = registry_with_vue();
    let cache = store.path().to_str().unwrap_or_default();
    let settings = [
        ("npm_config_registry", server.url.as_str()),
        ("AXLE_CACHE_DIR", cache),
    ];

    for args in [
        &["generate", "vue:app", "admin"][..],
        &["generate", "app", "admin", "--with", "vue:app"][..],
    ] {
        let output = axle!(dir.path(), args, &settings);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        assert!(
            stderr(&output)
                .contains("the plugin vue isn't added to axle.toml, so its generators can't run"),
            "{}",
            stderr(&output)
        );
    }
    assert_eq!(read(dir.path(), "axle.toml"), "");

    let output = axle!(
        dir.path(),
        &["generate", "vue:app", "admin", "--add"],
        &settings
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stderr(&output)
            .contains("Added the plugin vue from npm:@axle-rs/plugin-vue@1.0.0 to axle.toml."),
        "{}",
        stderr(&output)
    );
    assert!(
        read(dir.path(), "axle.toml").starts_with(
            "[plugins.vue]\nsource = \"npm:@axle-rs/plugin-vue@1.0.0\"\nhash = \"sha256-"
        ),
        "{}",
        read(dir.path(), "axle.toml")
    );
    assert!(dir.path().join("apps/admin/package.json").is_file());
}

#[test]
fn asks_before_adding_a_generators_plugin() {
    let (dir, server, store) = registry_with_vue();
    let cache = store.path().to_str().unwrap_or_default();
    let terminal = Terminal::start(
        env!("CARGO_BIN_EXE_axle"),
        dir.path(),
        &["generate", "vue:app", "admin"],
        &[
            ("npm_config_registry", server.url.as_str()),
            ("AXLE_CACHE_DIR", cache),
        ],
    );
    let _ = terminal.wait_for("The plugin vue isn't added to axle.toml yet. Add it?");
    terminal.press("\r");
    let finished = terminal.finish();
    assert_eq!(finished.code, 0, "{}", finished.screen);
    assert!(read(dir.path(), "axle.toml").contains("[plugins.vue]"));
    assert!(dir.path().join("apps/admin/package.json").is_file());
}

#[test]
fn adds_the_plugin_at_axles_own_version_when_the_registry_has_it() {
    let (dir, server, store) = registry_with_vue();
    let version = env!("CARGO_PKG_VERSION");
    server.add(
        &format!("/@axle-rs%2fplugin-vue/{version}"),
        format!(
            r#"{{ "version": "{version}", "dist": {{ "tarball": "{}/vue.tgz" }} }}"#,
            server.url
        )
        .into_bytes(),
    );
    let cache = store.path().to_str().unwrap_or_default();
    let output = axle!(
        dir.path(),
        &["add", "vue"],
        &[
            ("npm_config_registry", server.url.as_str()),
            ("AXLE_CACHE_DIR", cache),
        ]
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        read(dir.path(), "axle.toml")
            .contains(&format!("source = \"npm:@axle-rs/plugin-vue@{version}\"")),
        "{}",
        read(dir.path(), "axle.toml")
    );
    assert_eq!(server.hits("/@axle-rs%2fplugin-vue/latest"), 0);
}

#[test]
fn writes_typescript_when_the_repository_shares_a_typescript_config() {
    let dir = repo(&[
        ("package.json", ROOT),
        (
            "packages/typescript-config/package.json",
            r#"{ "name": "@repo/typescript-config" }"#,
        ),
    ]);
    let output = axle!(dir.path(), &["generate", "package", "tools"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let tools = dir.path().join("packages/tools");
    assert!(tools.join("src/index.ts").is_file());
    let manifest: serde_json::Value =
        serde_json::from_str(&read(&tools, "package.json")).expect("JSON");
    assert_eq!(manifest["devDependencies"]["typescript"], "~6.0.3");
    assert_eq!(manifest["scripts"]["build"], "tsc -p tsconfig.build.json");
}
