use axle_globwalk::{Error, Matcher, is_glob};

#[test]
fn matches_paths_that_a_pattern_includes_and_none_excludes() {
    let matcher = Matcher::new(["./src/**/*.ts", "!src/**/*.test.ts", "docs/"])
        .expect("the patterns are valid");
    assert!(matcher.matches("src/a/b.ts"));
    assert!(!matcher.matches("src/a/b.test.ts"));
    assert!(!matcher.matches("lib/b.ts"));
    assert!(matcher.matches("docs"));
    assert!(!matcher.is_empty());
}

#[test]
fn keeps_folders_apart_in_a_single_star() {
    let matcher = Matcher::new(["src/*.ts"]).expect("the pattern is valid");
    assert!(matcher.matches("src/a.ts"));
    assert!(!matcher.matches("src/a/b.ts"));
}

#[test]
fn takes_patterns_with_their_exclusion_given_apart() {
    let matcher = Matcher::from_pairs([("**/*.md", false), ("CHANGELOG.md", true)])
        .expect("the patterns are valid");
    assert!(matcher.matches("docs/guide.md"));
    assert!(!matcher.matches("CHANGELOG.md"));
}

#[test]
fn matches_nothing_without_a_pattern_to_include() {
    let matcher = Matcher::new(["!dist/**"]).expect("the pattern is valid");
    assert!(matcher.is_empty());
    assert!(!matcher.matches("src/a.ts"));
}

#[test]
fn names_the_pattern_that_is_not_valid() {
    let Err(Error::InvalidPattern { pattern, .. }) = Matcher::new(["src/[a.ts"]) else {
        panic!("an unclosed class is a mistake");
    };
    assert_eq!(pattern, "src/[a.ts");
}

#[test]
fn tells_a_glob_from_a_plain_name() {
    assert!(is_glob("apps/*"));
    assert!(is_glob("file?.ts"));
    assert!(is_glob("{a,b}"));
    assert!(!is_glob("apps/web"));
}
