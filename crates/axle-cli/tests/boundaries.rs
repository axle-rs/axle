use axle_test_utils::{TempDir, axle, repo, stderr, stdout, write};
use serde_json::Value;

const RULES: &str = "[boundaries]\nignoreImports = [\"~/*\"]\n\n[[boundaries.rules]]\ntag = \"type:app\"\nallow = [\"type:lib\"]\n";

fn shop() -> TempDir {
    repo(&[
        (
            "package.json",
            r#"{ "name": "shop", "private": true, "workspaces": ["apps/*", "packages/*"], "devDependencies": { "typescript": "*" } }"#,
        ),
        ("axle.toml", RULES),
        (
            "apps/web/package.json",
            r#"{ "name": "web", "dependencies": { "ui": "*", "react": "*" } }"#,
        ),
        ("apps/web/axle.toml", "tags = [\"type:app\"]\n"),
        (
            "apps/web/src/main.tsx",
            "import { Admin } from 'admin'\nimport { Button } from 'ui'\nimport { createRoot } from 'react-dom/client'\n",
        ),
        ("apps/admin/package.json", r#"{ "name": "admin" }"#),
        ("apps/admin/axle.toml", "tags = [\"type:app\"]\n"),
        ("apps/admin/src/index.ts", "export const Admin = 1\n"),
        (
            "packages/ui/package.json",
            r#"{ "name": "ui", "devDependencies": { "@types/react": "*" } }"#,
        ),
        ("packages/ui/axle.toml", "tags = [\"type:lib\"]\n"),
        (
            "packages/ui/src/index.ts",
            "import { readFile } from 'node:fs'\nimport { join } from 'path'\nimport type { FC } from 'react'\nimport { theme } from '#theme'\nimport { icons } from '~/icons'\nimport { tokens } from 'ui/tokens'\nimport ts from 'typescript'\nimport { Admin } from '../../../apps/admin/src/index.ts'\nimport { z } from 'zod'\n",
        ),
    ])
}

#[test]
fn reports_each_broken_rule_and_import_with_its_file_and_fix() {
    let dir = shop();
    let output = axle!(dir.path(), &["boundaries"]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    let errors = stderr(&output);
    for expected in [
        "apps/web/src/main.tsx:1 imports admin, but projects tagged type:app may only depend on type:lib",
        "Move what web needs from admin into a project tagged type:lib, or change the rule in axle.toml.",
        "apps/web/src/main.tsx:1 imports admin, which apps/web/package.json doesn't declare",
        "apps/web/src/main.tsx:3 imports react-dom, which apps/web/package.json doesn't declare",
        "packages/ui/src/index.ts:8 imports ../../../apps/admin/src/index.ts, which is inside admin",
        "packages/ui/src/index.ts:9 imports zod, which packages/ui/package.json doesn't declare",
        "Add zod to the dependencies in packages/ui/package.json, for example with npm install zod --workspace packages/ui, so",
    ] {
        assert!(errors.contains(expected), "{expected}\n{errors}");
    }
    assert_eq!(errors.matches("error:").count(), 5, "{errors}");
    assert!(
        stdout(&output).contains("5 problems in 3 projects, 3 dependencies and 11 imports."),
        "{}",
        stdout(&output)
    );

    let output = axle!(dir.path(), &["boundaries", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let report: Value = serde_json::from_str(&stdout(&output)).expect("JSON");
    let problems = report["problems"].as_array().expect("problems");
    assert_eq!(problems.len(), 5);
    assert_eq!(problems[0]["code"], "boundary-broken");
    assert_eq!(problems[0]["project"], "web");
    assert_eq!(problems[0]["file"], "apps/web/src/main.tsx");
    assert_eq!(problems[0]["line"], 1);

    let output = axle!(dir.path(), &["boundaries", "--filter", "admin"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "No problems in 1 project, 0 dependencies and 0 imports.\n"
    );
}

#[test]
fn passes_once_the_problems_are_fixed() {
    let dir = shop();
    write(
        dir.path(),
        &[
            (
                "apps/web/src/main.tsx",
                "import { Button } from 'ui'\nimport { createRoot } from 'react-dom/client'\n",
            ),
            (
                "apps/web/package.json",
                r#"{ "name": "web", "dependencies": { "ui": "*", "react": "*", "react-dom": "*" } }"#,
            ),
            ("packages/ui/src/index.ts", "import { z } from 'zod'\n"),
        ],
    );
    write(
        dir.path(),
        &[(
            "axle.toml",
            "[boundaries]\nundeclaredImports = false\n\n[[boundaries.rules]]\ntag = \"type:app\"\nallow = [\"type:lib\"]\n",
        )],
    );
    let output = axle!(dir.path(), &["boundaries"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "No problems in 3 projects, 1 dependency and 3 imports.\n"
    );

    write(
        dir.path(),
        &[(
            "apps/web/package.json",
            r#"{ "name": "web", "dependencies": { "ui": "*", "admin": "*" } }"#,
        )],
    );
    let output = axle!(dir.path(), &["boundaries"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("apps/web/package.json:1 makes web depend on admin, but projects tagged type:app may only depend on type:lib"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn finds_the_real_line_and_reports_each_package_once() {
    let dir = repo(&[
        ("package.json", r#"{ "name": "single" }"#),
        (
            "src/index.ts",
            "// import { z } from 'zod'\nimport { z } from 'zod'\nimport { parse } from 'zod'\n",
        ),
        ("src/other.ts", "import { z } from 'zod'\n"),
    ]);
    let output = axle!(dir.path(), &["boundaries"]);
    assert_eq!(output.status.code(), Some(1));
    let errors = stderr(&output);
    assert!(
        errors.contains("src/index.ts:2 imports zod, which package.json doesn't declare"),
        "{errors}"
    );
    assert_eq!(errors.matches("error:").count(), 1, "{errors}");
    assert!(
        stdout(&output).contains("1 problem in 1 project, 0 dependencies and 2 imports."),
        "{}",
        stdout(&output)
    );
}

#[test]
fn follows_implicit_dependencies_and_projects() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "shop", "private": true, "workspaces": ["apps/*"] }"#,
        ),
        (
            "axle.toml",
            "projects = [\"scripts\"]\n\n[[boundaries.rules]]\ntag = \"type:app\"\ndeny = [\"type:app\"]\n",
        ),
        (
            "apps/web/package.json",
            r#"{ "name": "web", "dependencies": { "admin": "*" } }"#,
        ),
        (
            "apps/web/axle.toml",
            "tags = [\"type:app\"]\nimplicitDependencies = [\"!admin\"]\n",
        ),
        (
            "apps/web/src/main.ts",
            "import { run } from '../../../scripts/run.ts'\n",
        ),
        ("apps/admin/package.json", r#"{ "name": "admin" }"#),
        (
            "apps/admin/axle.toml",
            "tags = [\"type:app\"]\nimplicitDependencies = [\"web\"]\n",
        ),
        ("scripts/axle.toml", "name = \"scripts\"\n"),
        ("scripts/run.ts", "export const run = 1\n"),
    ]);
    let output = axle!(dir.path(), &["boundaries"]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    let errors = stderr(&output);
    for expected in [
        "apps/admin/axle.toml:2 gives admin an implicit dependency on web, but projects tagged type:app may not depend on type:app",
        "apps/web/src/main.ts:1 imports ../../../scripts/run.ts, which is inside scripts",
        "Move what web needs from scripts into a package both can depend on, and import it by that package's name.",
    ] {
        assert!(errors.contains(expected), "{expected}\n{errors}");
    }
    assert!(!errors.contains("makes web depend on admin"), "{errors}");
    assert_eq!(errors.matches("error:").count(), 2, "{errors}");
}

#[test]
fn names_the_line_of_a_peer_dependency() {
    let dir = repo(&[
        (
            "package.json",
            r#"{ "name": "shop", "private": true, "workspaces": ["apps/*", "packages/*"] }"#,
        ),
        (
            "axle.toml",
            "[[boundaries.rules]]\ntag = \"type:app\"\ndeny = [\"type:lib\"]\n",
        ),
        (
            "apps/web/package.json",
            r#"{ "name": "web", "description": "ui", "peerDependencies": { "ui": "*" } }"#,
        ),
        ("apps/web/axle.toml", "tags = [\"type:app\"]\n"),
        (
            "apps/admin/package.json",
            "{\n  \"name\": \"admin\",\n  \"pnpm\": { \"overrides\": { \"ui\": \"*\" } },\n  \"devDependencies\": {\n    \"ui\": \"*\"\n  }\n}\n",
        ),
        ("apps/admin/axle.toml", "tags = [\"type:app\"]\n"),
        ("packages/ui/package.json", r#"{ "name": "ui" }"#),
        ("packages/ui/axle.toml", "tags = [\"type:lib\"]\n"),
    ]);
    let output = axle!(dir.path(), &["boundaries"]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    let errors = stderr(&output);
    for expected in [
        "apps/web/package.json:1 makes web depend on ui",
        "apps/admin/package.json:5 makes admin depend on ui",
    ] {
        assert!(errors.contains(expected), "{expected}\n{errors}");
    }
}
