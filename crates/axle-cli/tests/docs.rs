use axle_test_utils::{axle, repo, stdout};
use serde_json::Value;

fn found(words: &[&str]) -> Value {
    let dir = repo(&[]);
    let mut arguments = vec!["docs"];
    arguments.extend_from_slice(words);
    arguments.push("--json");
    let output = axle!(dir.path(), &arguments);
    assert!(output.status.success(), "{}", stdout(&output));
    serde_json::from_slice(&output.stdout).expect("the pages are JSON")
}

fn urls(report: &Value) -> Vec<&str> {
    report["pages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|page| page["url"].as_str())
        .collect()
}

#[test]
fn finds_the_page_about_a_subject_first() {
    let report = found(&["remote", "cache"]);
    assert_eq!(report["query"], "remote cache");
    let first = &report["pages"][0];
    assert_eq!(first["title"], "Remote cache");
    assert_eq!(
        first["url"],
        "https://axlers.dev/docs/reference/remote-cache/"
    );
    assert_eq!(
        first["markdown"],
        "https://axlers.dev/docs/reference/remote-cache.md"
    );
    assert!(urls(&report).len() > 1, "{report}");
}

#[test]
fn finds_the_page_of_a_message_by_its_code() {
    let report = found(&["remote-cache-unreachable"]);
    assert_eq!(
        urls(&report)[0],
        "https://axlers.dev/docs/messages/remote-cache-unreachable/"
    );
}

#[test]
fn points_at_a_section_of_the_page() {
    let report = found(&["splitting", "a", "run"]);
    let sections = report["pages"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|page| page["sections"].as_array().into_iter().flatten())
        .filter_map(|section| section["url"].as_str())
        .collect::<Vec<_>>();
    assert!(
        sections.contains(&"https://axlers.dev/docs/reference/run/#splitting-a-run-across-ci-jobs"),
        "{report}"
    );
}

#[test]
fn says_where_the_documentation_is_without_words_and_when_nothing_matches() {
    let dir = repo(&[]);
    let output = axle!(dir.path(), &["docs"]);
    assert!(output.status.success());
    assert!(
        stdout(&output).contains("https://axlers.dev/sitemap.md"),
        "{}",
        stdout(&output)
    );
    let output = axle!(dir.path(), &["docs", "qwertyuiop"]);
    assert!(output.status.success());
    assert!(
        stdout(&output).contains("No page is about \"qwertyuiop\""),
        "{}",
        stdout(&output)
    );
    assert_eq!(found(&["qwertyuiop"])["pages"], serde_json::json!([]));
}
