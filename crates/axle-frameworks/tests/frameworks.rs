use axle_frameworks::{FRAMEWORKS, detect, env_files, variables};
use axle_test_utils::repo;

const NONE: [String; 0] = [];

fn names(dependencies: &[&str]) -> Vec<&'static str> {
    detect(dependencies.iter().copied())
        .iter()
        .map(|framework| framework.name)
        .collect()
}

fn environment(names: &[&str]) -> Vec<(String, String)> {
    names
        .iter()
        .map(|&name| (name.to_owned(), format!("value of {name}")))
        .collect()
}

#[test]
fn finds_frameworks_from_dependencies() {
    assert_eq!(names(&["next", "react", "vite"]), ["Next.js", "Vite"]);
    assert_eq!(names(&["@sveltejs/kit"]), ["SvelteKit"]);
    assert_eq!(names(&["react", "next-auth"]), [""; 0]);
}

#[test]
fn takes_only_the_variables_a_framework_builds_in() {
    let frameworks = detect(["next"]);
    let found = variables(
        &frameworks,
        environment(&["NEXT_PUBLIC_API", "NEXT_PUBLIC_", "API_SECRET", "VITE_KEY"]),
    );
    assert_eq!(found.keys().collect::<Vec<_>>(), ["NEXT_PUBLIC_API"]);
    assert_eq!(found["NEXT_PUBLIC_API"], "value of NEXT_PUBLIC_API");
}

#[test]
fn takes_no_variables_without_a_framework() {
    assert!(variables(&[], environment(&["NEXT_PUBLIC_API"])).is_empty());
}

#[test]
fn lists_the_env_files_in_a_package() {
    let dir = repo(&[
        ("web/.env", "A=1"),
        ("web/.env.local", "A=2"),
        ("web/.env.production.local", "A=3"),
        ("web/.envrc", "x"),
        ("web/.env.d/inner", "x"),
        ("web/env.ts", "x"),
    ]);
    let frameworks = detect(["vite"]);
    let folder = dir.path().join("web");
    assert_eq!(
        env_files(&frameworks, &folder).expect("the folder is read"),
        [".env", ".env.local", ".env.production.local"]
    );
    assert_eq!(env_files(&[], &folder).expect("nothing is read"), NONE);
    assert_eq!(
        env_files(&frameworks, &dir.path().join("missing")).expect("a missing folder has none"),
        NONE
    );
}

#[test]
fn gives_every_framework_a_distinct_dependency_and_a_prefix() {
    for (position, framework) in FRAMEWORKS.iter().enumerate() {
        assert!(!framework.env_prefixes.is_empty(), "{}", framework.name);
        assert!(
            FRAMEWORKS[position + 1..]
                .iter()
                .all(|other| other.dependency != framework.dependency),
            "{}",
            framework.name
        );
    }
}
