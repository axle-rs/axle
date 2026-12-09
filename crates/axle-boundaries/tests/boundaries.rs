use std::collections::BTreeSet;

use axle_boundaries::{
    Code, Dependency, Import, Rule, Side, Via, broken, declares, ignored, import, package_name,
};

fn tags(list: &[&str]) -> Vec<String> {
    list.iter().map(|tag| (*tag).to_owned()).collect()
}

fn rule(tag: &str, allow: Option<&[&str]>, deny: &[&str]) -> Rule {
    Rule {
        tag: tag.to_owned(),
        allow: allow.map(tags),
        deny: tags(deny),
    }
}

fn messages(rules: &[Rule], from: &[String], to: &[String], via: Via) -> Vec<String> {
    broken(
        rules,
        &Dependency {
            from: Side {
                name: "web",
                tags: from,
            },
            to: Side {
                name: "admin",
                tags: to,
            },
            via,
            file: "apps/web/package.json".to_owned(),
            line: Some(4),
        },
    )
    .into_iter()
    .map(|problem| {
        assert_eq!(problem.code, Code::BoundaryBroken);
        assert_eq!(problem.project, "web");
        format!("{} | {}", problem.message, problem.hint)
    })
    .collect()
}

#[test]
fn checks_allow_and_deny_for_every_rule_that_matches() {
    let app = tags(&["type:app", "scope:shop"]);
    let lib = tags(&["type:lib"]);
    let rules = [
        rule("type:app", Some(&["type:lib", "type:util"]), &[]),
        rule("*", None, &["scope:shop"]),
    ];
    assert_eq!(
        messages(&rules, &app, &lib, Via::Manifest),
        Vec::<String>::new()
    );
    assert_eq!(
        messages(&rules, &app, &app, Via::Manifest),
        [
            "apps/web/package.json:4 makes web depend on admin, but projects tagged type:app may only depend on type:lib or type:util | Move what web needs from admin into a project tagged type:lib or type:util, or change the rule in axle.toml.",
            "apps/web/package.json:4 makes web depend on admin, but no project may depend on scope:shop | Remove the dependency of web on admin, or change the rule in axle.toml.",
        ]
    );
    assert_eq!(
        messages(&rules, &tags(&[]), &tags(&[]), Via::Import),
        Vec::<String>::new()
    );
    assert_eq!(
        messages(&[rule("*", Some(&[]), &[])], &tags(&[]), &lib, Via::Plugin),
        [
            "a plugin makes web depend on admin, but no project may depend on another project | Remove the dependency of web on admin, or change the rule in axle.toml."
        ]
    );
}

#[test]
fn sorts_imports_into_relative_packages_and_the_rest() {
    assert_eq!(import("./button"), Import::Relative("./button"));
    assert_eq!(import("../ui/src"), Import::Relative("../ui/src"));
    assert_eq!(import("react-dom/client"), Import::Package("react-dom"));
    assert_eq!(import("@acme/ui/button"), Import::Package("@acme/ui"));
    for other in [
        "node:fs",
        "fs",
        "fs/promises",
        "#utils",
        "virtual:icons",
        "@/components",
        "~/lib",
        "/abs",
        "",
    ] {
        assert_eq!(import(other), Import::Other, "{other}");
    }
    assert_eq!(package_name("@acme"), None);
}

#[test]
fn counts_type_packages_and_ignores_patterns() {
    let declared: BTreeSet<String> = ["@types/lodash", "@types/acme__ui", "zod"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert!(declares(&declared, "lodash"));
    assert!(declares(&declared, "@acme/ui"));
    assert!(declares(&declared, "zod"));
    assert!(!declares(&declared, "react"));
    let patterns = tags(&["~/*", "virtual-*-icons", "exact"]);
    assert!(ignored(&patterns, "~/lib/a"));
    assert!(ignored(&patterns, "virtual-big-icons"));
    assert!(ignored(&patterns, "exact"));
    assert!(!ignored(&patterns, "exactly"));
    assert!(!ignored(&patterns, "virtual-icons-x"));
}
