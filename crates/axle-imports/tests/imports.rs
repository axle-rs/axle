use std::fs;

use axle_imports::{imports, specifiers};
use axle_test_utils::{repo, write};

#[test]
fn finds_every_kind_of_import() {
    let source = r#"
import React from "react";
import { a, b } from '@acme/ui'
import type { Props } from "@acme/types";
import * as path from "node:path";
import "./styles.css";
export { c } from "../shared/c.js";
export * from "@acme/all";
const lazy = await import("@acme/lazy");
const old = require('lodash/get');
"#;
    assert_eq!(
        specifiers(source),
        [
            "react",
            "@acme/ui",
            "@acme/types",
            "node:path",
            "./styles.css",
            "../shared/c.js",
            "@acme/all",
            "@acme/lazy",
            "lodash/get",
        ]
    );
}

#[test]
fn ignores_imports_in_comments_strings_templates_and_regexes() {
    let source = r#"
// import a from "commented"
/* import b from "blocked" */
const text = "import c from 'quoted'";
const template = `import d from "templated" ${value + `${nested}`} still a template`;
const pattern = /import e from "regex"/g;
const half = total / 2; const other = require("after-division");
object.require("not-a-call");
const meta = import.meta.url;
export const answer = 42;
const notFrom = Array.from("letters");
const message = <p>Don't import this</p>;
import real from "real";
"#;
    assert_eq!(specifiers(source), ["after-division", "real"]);
}

#[test]
fn reads_only_the_files_that_changed_since_last_time() {
    let root = repo(&[
        (
            "packages/web/src/app.tsx",
            "import { ui } from '@acme/ui'\n",
        ),
        ("packages/web/src/notes.md", "import x from 'not-code'\n"),
        ("node_modules/x/index.js", "import y from 'dependency'\n"),
    ]);
    let first = imports(root.path());
    assert_eq!(
        first.into_iter().collect::<Vec<_>>(),
        [(
            "packages/web/src/app.tsx".to_owned(),
            vec!["@acme/ui".to_owned()]
        )]
    );
    let kept = root.path().join(".axle/imports.json");
    let text = fs::read_to_string(&kept).expect("the imports are kept");
    let changed = text.replace("@acme/ui", "@acme/xx");
    fs::write(&kept, changed).expect("the kept imports are changed");
    assert_eq!(
        imports(root.path())["packages/web/src/app.tsx"],
        ["@acme/xx"]
    );
    write(
        root.path(),
        &[(
            "packages/web/src/app.tsx",
            "import { api } from '@acme/api-client'\n",
        )],
    );
    assert_eq!(
        imports(root.path())["packages/web/src/app.tsx"],
        ["@acme/api-client"]
    );
}
