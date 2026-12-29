use std::path::{Path, PathBuf};
use std::process::Output;

use axle_test_utils::{TempDir, Terminal, axle, git_identity, read, repo, stderr, stdout};

const UP: &str = "\x1b[A";
const DOWN: &str = "\x1b[B";
const CTRL_C: &str = "\x03";

fn templates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/templates")
}

fn create(dir: &TempDir, args: &[&str], user_agent: &str) -> Output {
    let templates = templates();
    let mut env = vec![
        ("AXLE_TEMPLATES", templates.to_str().expect("a UTF-8 path")),
        ("npm_config_user_agent", user_agent),
    ];
    let identity = git_identity(dir.path());
    env.extend(
        identity
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str())),
    );
    let mut all = vec!["create"];
    all.extend_from_slice(args);
    axle!(dir.path(), &all, &env)
}

fn manifest(dir: &Path) -> serde_json::Value {
    serde_json::from_str(&read(dir, "package.json")).expect("package.json is JSON")
}

#[test]
fn sets_the_template_up_for_each_package_manager() {
    for (manager, agent) in [
        ("pnpm", "pnpm/10.30.1 npm/? node/v26.0.0"),
        ("npm", "npm/11.6.0 node/v26.0.0"),
        ("yarn", "yarn/4.12.0 npm/? node/v26.0.0"),
        ("bun", "bun/1.3.4 npm/? node/v26.0.0"),
        ("nub", "nub/0.5.0 npm/? node/v26.0.0"),
        ("aube", "aube/1.2.0 npm/? node/v26.0.0"),
    ] {
        let dir = repo(&[]);
        let output = create(
            &dir,
            &[
                "shop",
                "--template",
                "web",
                "--pm",
                manager,
                "--no-install",
                "--no-git",
            ],
            agent,
        );
        assert!(output.status.success(), "{manager}: {}", stderr(&output));
        let shop = dir.path().join("shop");
        let root = manifest(&shop);
        assert_eq!(root["name"], "shop", "{manager}");
        assert_eq!(
            root["devDependencies"]["@axle-rs/axle"],
            format!("^{}", env!("CARGO_PKG_VERSION")),
            "{manager}"
        );
        let version = agent
            .split(' ')
            .next()
            .and_then(|first| first.split_once('/'))
            .map_or_default(|(_, version)| version);
        assert_eq!(root["packageManager"], format!("{manager}@{version}"));
        assert!(shop.join("apps/web/build.js").is_file(), "{manager}");
        assert_eq!(
            read(&shop, "axle.toml"),
            "#:schema ./node_modules/@axle-rs/axle/axle.schema.json\n",
            "{manager}"
        );
        assert_eq!(
            shop.join("pnpm-workspace.yaml").is_file(),
            manager == "pnpm"
        );
        assert_eq!(root.get("workspaces").is_none(), manager == "pnpm");
        assert_eq!(shop.join(".yarnrc.yml").is_file(), manager == "yarn");
        assert_eq!(
            std::fs::read_to_string(shop.join(".gitignore"))
                .unwrap_or_default()
                .contains(".yarn/*\n!.yarn/patches\n"),
            manager == "yarn",
            "{manager}"
        );
        assert!(stdout(&output).contains("cd shop"), "{manager}");
        let readme = read(&shop, "README.md");
        assert!(
            readme.starts_with(
                "# shop
"
            ),
            "{manager}: {readme}"
        );
        assert!(
            readme.contains(&format!("{manager} install")),
            "{manager}: {readme}"
        );
        assert!(!readme.contains("{{"), "{manager}: {readme}");
        assert!(!shop.join(".git").exists(), "{manager}");
    }
}

#[test]
fn turns_the_pnpm_workspace_into_the_workspaces_field() {
    let dir = repo(&[]);
    let output = create(
        &dir,
        &[
            "shop",
            "--template",
            "web",
            "--pm",
            "npm",
            "--no-install",
            "--no-git",
        ],
        "",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let shop = dir.path().join("shop");
    assert_eq!(
        manifest(&shop)["workspaces"],
        serde_json::json!(["apps/*", "packages/*"])
    );
    assert!(
        read(&shop, "package.json").starts_with(
            "{\n    \"name\": \"shop\",\n    \"private\": true,\n    \"workspaces\": ["
        )
    );
}

#[test]
fn leaves_yarn_one_without_a_yarnrc() {
    let dir = repo(&[]);
    let output = create(
        &dir,
        &[
            "shop",
            "--template",
            "empty",
            "--pm",
            "yarn",
            "--no-install",
            "--no-git",
        ],
        "yarn/1.22.22 npm/? node/v26.0.0",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!dir.path().join("shop/.yarnrc.yml").exists());
}

#[test]
fn uses_the_defaults_when_asked_nothing() {
    let dir = repo(&[]);
    let output = create(
        &dir,
        &["--yes", "--no-install", "--no-git"],
        "npm/11.6.0 node/v26.0.0",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let created = dir.path().join("my-monorepo");
    assert!(created.join("package.json").is_file());
    assert!(!created.join("apps").exists());
    assert!(stdout(&output).contains("npm install"));
    assert!(!stdout(&output).contains("npm run build"));
    assert!(
        stdout(&output).ends_with("  npm install\n  npx --no axle generate app\n"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn writes_the_ci_workflow_and_the_first_commit() {
    let dir = repo(&[]);
    let output = create(
        &dir,
        &[
            "shop",
            "--template",
            "web",
            "--pm",
            "npm",
            "--ci",
            "github",
            "--no-install",
        ],
        "npm/11.6.0 node/v26.0.0",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let shop = dir.path().join("shop");
    assert!(read(&shop, ".github/workflows/axle.yml").contains("run build --affected"));
    assert!(stdout(&output).contains("  npm run build\n\nBuild again"));
    let log = axle_test_utils::git(&shop, &["log", "--format=%s"]);
    assert_eq!(log.trim(), "Initial commit from axle create");
    let branch = axle_test_utils::git(&shop, &["branch", "--show-current"]);
    assert_eq!(branch.trim(), "main");
    let status = axle_test_utils::git(&shop, &["status", "--porcelain"]);
    assert!(status.trim().is_empty(), "{status}");
}

#[test]
fn keeps_going_when_a_plugin_cant_be_added() {
    let dir = repo(&[]);
    let output = create(
        &dir,
        &[
            "lib",
            "--template",
            "broken",
            "--pm",
            "pnpm",
            "--no-install",
            "--no-git",
        ],
        "pnpm/10.30.1 npm/? node/v26.0.0",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stderr(&output).contains("no plugin named no-such-plugin"));
    assert!(stdout(&output).contains("pnpm exec axle add no-such-plugin"));
    assert_eq!(
        read(&dir.path().join("lib"), "axle.toml"),
        "#:schema ./node_modules/@axle-rs/axle/axle.schema.json\n"
    );
}

fn linted(linter: &str, formatter: &str, manager: &str) -> (TempDir, PathBuf) {
    let dir = repo(&[]);
    let output = create(
        &dir,
        &[
            "shop",
            "--template",
            "linted",
            "--pm",
            manager,
            "--linter",
            linter,
            "--formatter",
            formatter,
            "--no-install",
            "--no-git",
        ],
        "pnpm/10.30.1 npm/? node/v26.0.0",
    );
    assert!(output.status.success(), "{linter}: {}", stderr(&output));
    let shop = dir.path().join("shop");
    (dir, shop)
}

#[test]
fn keeps_both_linters_and_adds_the_formatter() {
    let (_dir, shop) = linted("oxlint-eslint", "prettier", "pnpm");
    let web = shop.join("apps/web");
    let app = manifest(&web);
    assert_eq!(app["scripts"]["lint"], "oxlint && eslint .");
    assert_eq!(
        app["scripts"]["format"],
        "prettier --write . --ignore-path ../../.gitignore --ignore-path .gitignore --ignore-path .prettierignore"
    );
    assert_eq!(
        app["devDependencies"]["@repo/prettier-config"],
        "workspace:*"
    );
    assert_eq!(app["devDependencies"]["prettier"], "^3.10.2");
    assert_eq!(
        read(&web, "prettier.config.mjs"),
        "export { default } from '@repo/prettier-config'\n"
    );
    assert!(shop.join("packages/prettier-config/index.mjs").is_file());
    assert!(read(&shop, "packages/eslint-config/oxlint.mjs").contains("buildFromOxlintConfig"));
    assert_eq!(manifest(&shop)["scripts"]["format"], "axle run format");
    assert!(read(&shop, "README.md").contains("pnpm build\npnpm lint\npnpm format\n```"));
    let names: Vec<String> = app["devDependencies"]
        .as_object()
        .expect("devDependencies")
        .keys()
        .cloned()
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
    assert_eq!(
        read(&shop, ".gitignore"),
        "node_modules/\n.axle/\n\n/apps/web/dist\n.env*\nexpo-env.d.ts\n"
    );
    assert_eq!(read(&web, ".gitignore"), "expo-env.d.ts\n");
    assert!(
        read(&shop.join("packages/prettier-config"), "README.md")
            .starts_with("# @repo/prettier-config\n")
    );
}

#[test]
fn leaves_out_the_linter_that_wasnt_chosen() {
    let (_dir, shop) = linted("oxlint", "none", "pnpm");
    let web = shop.join("apps/web");
    let app = manifest(&web);
    assert_eq!(app["scripts"]["lint"], "oxlint");
    assert!(app["scripts"].get("format").is_none());
    for gone in ["eslint", "eslint-plugin-react-hooks", "@repo/eslint-config"] {
        assert!(app["devDependencies"].get(gone).is_none(), "{gone}");
    }
    assert!(!web.join("eslint.config.mjs").exists());
    assert!(web.join("oxlint.config.mts").is_file());
    assert!(!shop.join("packages/eslint-config").exists());
    assert!(manifest(&shop)["scripts"].get("format").is_none());

    let (_dir, shop) = linted("eslint", "oxfmt", "pnpm");
    let web = shop.join("apps/web");
    let app = manifest(&web);
    assert_eq!(app["scripts"]["lint"], "eslint .");
    assert_eq!(app["scripts"]["format"], "oxfmt");
    assert!(app["devDependencies"].get("oxlint").is_none());
    assert!(app["devDependencies"].get("@repo/oxlint-config").is_none());
    assert!(!web.join("oxlint.config.mts").exists());
    assert!(!shop.join("packages/oxlint-config").exists());
    assert_eq!(
        read(&shop, "packages/eslint-config/oxlint.mjs"),
        "export default []\n"
    );
    let eslint_config = manifest(&shop.join("packages/eslint-config"));
    assert!(
        eslint_config["devDependencies"]
            .get("eslint-plugin-oxlint")
            .is_none()
    );
    assert!(
        eslint_config["devDependencies"]
            .get("@repo/oxlint-config")
            .is_none()
    );
    assert!(read(&web, "oxfmt.config.mts").contains("@repo/oxfmt-config"));
}

#[test]
fn uses_biome_for_both_or_no_linter_at_all() {
    let (_dir, shop) = linted("biome", "prettier", "pnpm");
    let web = shop.join("apps/web");
    let app = manifest(&web);
    assert_eq!(app["scripts"]["lint"], "biome lint");
    assert_eq!(app["scripts"]["format"], "biome format --write");
    assert_eq!(app["devDependencies"]["@biomejs/biome"], "^2.6.10");
    assert!(app["devDependencies"].get("prettier").is_none());
    assert!(read(&web, "biome.json").contains("@repo/biome-config/biome"));
    assert!(shop.join("packages/biome-config/biome.json").is_file());
    for gone in ["eslint-config", "oxlint-config", "prettier-config"] {
        assert!(!shop.join("packages").join(gone).exists(), "{gone}");
    }
    assert!(shop.join("packages/typescript-config").is_dir());

    let (_dir, shop) = linted("none", "none", "pnpm");
    let app = manifest(&shop.join("apps/web"));
    assert!(app["scripts"].get("lint").is_none());
    assert_eq!(app["scripts"]["build"], "tsc");
    assert!(manifest(&shop)["scripts"].get("lint").is_none());
    assert!(read(&shop, "README.md").contains("pnpm build\n```"));
    assert_eq!(
        app["devDependencies"]["@repo/typescript-config"],
        "workspace:*"
    );
}

#[test]
fn lists_formatting_as_a_next_step_when_nothing_was_installed() {
    let dir = repo(&[]);
    let output = create(
        &dir,
        &[
            "shop",
            "--template",
            "linted",
            "--pm",
            "bun",
            "--formatter",
            "oxfmt",
            "--no-install",
            "--no-git",
        ],
        "bun/1.3.4 npm/? node/v26.0.0",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("  bun install\n  bun run format\n"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn names_the_root_apart_from_a_package_the_apps_depend_on() {
    let dir = repo(&[]);
    let output = create(
        &dir,
        &[
            "oxlint",
            "--template",
            "linted",
            "--pm",
            "yarn",
            "--no-install",
            "--no-git",
        ],
        "yarn/4.12.0 npm/? node/v26.0.0",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        manifest(&dir.path().join("oxlint"))["name"],
        "oxlint-monorepo"
    );
}

#[test]
fn links_the_config_packages_the_way_npm_understands() {
    let (_dir, shop) = linted("oxlint-eslint", "prettier", "npm");
    let app = manifest(&shop.join("apps/web"));
    for config in ["eslint", "oxlint", "prettier", "typescript"] {
        assert_eq!(
            app["devDependencies"][format!("@repo/{config}-config")],
            "*"
        );
    }
    let eslint_config = manifest(&shop.join("packages/eslint-config"));
    assert_eq!(eslint_config["devDependencies"]["@repo/oxlint-config"], "*");
}

#[test]
fn refuses_a_folder_that_has_files() {
    let dir = repo(&[("shop/notes.md", "mine\n")]);
    let output = create(&dir, &["shop", "--yes"], "");
    assert!(!output.status.success());
    assert!(stderr(&output).contains("already has files in it"));
    assert_eq!(read(&dir.path().join("shop"), "notes.md"), "mine\n");
}

#[test]
fn refuses_a_folder_that_cant_be_a_package_name() {
    let dir = repo(&[]);
    let output = create(&dir, &["My Shop", "--yes"], "");
    assert!(!output.status.success());
    assert!(stderr(&output).contains("can't be a package name"));
    assert!(!dir.path().join("My Shop").exists());
}

#[test]
fn names_the_templates_when_one_is_unknown() {
    let dir = repo(&[]);
    let output = create(&dir, &["shop", "--template", "cobol", "--yes"], "");
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("there's no template named cobol"),
        "{}",
        stderr(&output)
    );
    assert!(stderr(&output).contains("web, empty, broken"));
    assert!(!dir.path().join("shop").exists());
}

#[test]
fn prints_the_help_when_run_alone_outside_a_terminal() {
    let dir = repo(&[]);
    let output = axle!(dir.path(), &[]);
    assert!(output.status.success());
    assert!(stdout(&output).contains("Usage: axle"));
    assert!(!dir.path().join("my-monorepo").exists());
}

fn asked(dir: &TempDir, args: &[&str]) -> Terminal {
    let templates = templates();
    let mut env = vec![
        ("AXLE_TEMPLATES", templates.to_str().expect("a UTF-8 path")),
        ("npm_config_user_agent", "pnpm/10.30.1 npm/? node/v26.0.0"),
    ];
    let identity = git_identity(dir.path());
    env.extend(
        identity
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str())),
    );
    Terminal::start(env!("CARGO_BIN_EXE_axle"), dir.path(), args, &env)
}

#[test]
fn asks_each_question_in_turn() {
    let dir = repo(&[]);
    let terminal = asked(&dir, &["create"]);
    let _ = terminal.wait_for("Where should the monorepo go?");
    terminal.press("shop\r");
    let _ = terminal.wait_for("What are you building?");
    terminal.press(DOWN);
    terminal.press("\r");
    let _ = terminal.wait_for("Which package manager?");
    terminal.press(DOWN);
    terminal.press("\r");
    let _ = terminal.wait_for("Which linter?");
    terminal.press(DOWN);
    terminal.press(DOWN);
    terminal.press("\r");
    let _ = terminal.wait_for("Which formatter?");
    terminal.press(DOWN);
    terminal.press("\r");
    let _ = terminal.wait_for("Which CI service?");
    terminal.press(UP);
    terminal.press("\r");
    let _ = terminal.wait_for("Set up a Git repository?");
    terminal.press("n");
    let _ = terminal.wait_for("Install the dependencies?");
    terminal.press("n");
    let finished = terminal.finish();
    assert_eq!(finished.code, 0, "{}", finished.screen);
    for answer in [
        "Where should the monorepo go? shop",
        "What are you building? Frontend",
        "Which package manager? npm",
        "Which linter? ESLint",
        "Which formatter? Oxfmt",
        "Which CI service? None",
        "Set up a Git repository? No",
    ] {
        assert!(
            finished.screen.contains(answer),
            "{answer}:\n{}",
            finished.screen
        );
    }
    let shop = dir.path().join("shop");
    assert!(shop.join("apps/web/build.js").is_file());
    assert!(shop.join("apps/web/oxfmt.config.mts").is_file());
    assert!(shop.join("packages/oxfmt-config/index.mjs").is_file());
    assert!(manifest(&shop)["workspaces"].is_array());
    assert!(!shop.join(".git").exists());
    assert!(!shop.join(".github").exists());
}

#[test]
fn asks_again_when_the_folder_cant_be_used() {
    let dir = repo(&[("taken/notes.md", "mine\n")]);
    let terminal = asked(
        &dir,
        &[
            "create",
            "--template",
            "empty",
            "--pm",
            "npm",
            "--linter",
            "none",
            "--formatter",
            "none",
            "--ci",
            "none",
        ],
    );
    let _ = terminal.wait_for("Where should the monorepo go?");
    terminal.press("taken\r");
    let _ = terminal.wait_for("already has files in it");
    terminal.press("fresh\r");
    let _ = terminal.wait_for("Set up a Git repository?");
    terminal.press("n");
    let _ = terminal.wait_for("Install the dependencies?");
    terminal.press("n");
    let finished = terminal.finish();
    assert_eq!(finished.code, 0, "{}", finished.screen);
    assert!(dir.path().join("fresh/package.json").is_file());
}

#[test]
fn stops_without_writing_when_cancelled() {
    let dir = repo(&[]);
    let terminal = asked(&dir, &["create", "shop"]);
    let _ = terminal.wait_for("What are you building?");
    terminal.press(CTRL_C);
    let finished = terminal.finish();
    assert_eq!(finished.code, 130, "{}", finished.screen);
    assert!(
        finished.screen.contains("Nothing was created"),
        "{}",
        finished.screen
    );
    assert!(!dir.path().join("shop").exists());
}

#[test]
fn starts_when_axle_runs_alone_outside_a_repository() {
    let dir = repo(&[]);
    let terminal = asked(&dir, &[]);
    let _ = terminal.wait_for("Where should the monorepo go?");
    terminal.press(CTRL_C);
    let finished = terminal.finish();
    assert_eq!(finished.code, 130, "{}", finished.screen);
}
