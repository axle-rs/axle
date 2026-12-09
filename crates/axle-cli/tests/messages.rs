use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const PRINTED_IN_A_RUN: [&str; 4] = [
    "not-ready-in-time",
    "script-could-not-run",
    "task-failed",
    "undeclared-input",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sources(folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder)
        .expect("the folder is readable")
        .flatten()
    {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(fs::read_to_string(&path).expect("the source is readable"));
        }
    }
}

fn literal(text: &str) -> Option<&str> {
    let text = text.trim_start().strip_prefix('"')?;
    text.split_once('"').map(|(literal, _)| literal)
}

fn literals(text: &str) -> Vec<&str> {
    text.split('"').skip(1).step_by(2).collect()
}

fn body(text: &str) -> &str {
    let Some(open) = text.find('{') else {
        return "";
    };
    let mut depth = 0;
    for (position, character) in text[open..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &text[open..=open + position];
        }
    }
    ""
}

fn texts() -> Vec<String> {
    let mut texts = Vec::new();
    for entry in fs::read_dir(root().join("crates"))
        .expect("the crates are readable")
        .flatten()
    {
        let source = entry.path().join("src");
        if source.is_dir() {
            sources(&source, &mut texts);
        }
    }
    texts
}

fn codes() -> BTreeSet<String> {
    let texts = texts();
    let mut codes = BTreeSet::new();
    for text in &texts {
        for marker in ["Failed::new(", "Notice::new(", "code: "] {
            for (position, _) in text.match_indices(marker) {
                if let Some(code) = literal(&text[position + marker.len()..]) {
                    codes.insert(code.to_owned());
                }
            }
        }
        for (position, _) in text.match_indices("fn code(") {
            for code in literals(body(&text[position..])) {
                codes.insert(code.to_owned());
            }
        }
    }
    codes
}

fn pages() -> BTreeSet<String> {
    fs::read_dir(root().join("website/src/content/docs/docs/messages"))
        .expect("the message pages are readable")
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".mdx")
                .or_else(|| name.strip_suffix(".md"))
                .map(ToOwned::to_owned)
        })
        .collect()
}

#[test]
fn gives_every_error_and_warning_a_code_with_its_own_page() {
    let codes = codes();
    let pages = pages();
    let missing: Vec<&String> = codes.difference(&pages).collect();
    assert!(missing.is_empty(), "codes without a page: {missing:?}");
    let unused: Vec<&String> = pages
        .difference(&codes)
        .filter(|page| !PRINTED_IN_A_RUN.contains(&page.as_str()))
        .collect();
    assert!(unused.is_empty(), "pages without a code: {unused:?}");
    for page in PRINTED_IN_A_RUN {
        assert!(pages.contains(page), "{page}");
        assert!(!codes.contains(page), "{page}");
    }
}

#[test]
fn gives_every_error_and_warning_a_hint() {
    let mut empty = Vec::new();
    for text in texts() {
        for (position, _) in text.match_indices("fn hint(") {
            let hints = body(&text[position..]);
            if hints.contains("\"\"") || hints.contains("String::new()") {
                empty.push(hints.lines().take(3).collect::<Vec<_>>().join(" "));
            }
        }
        for marker in ["Failed::new(", "Notice::new("] {
            for (position, _) in text.match_indices(marker) {
                let call = &text[position + marker.len()..];
                let end = call.find(");").unwrap_or(call.len());
                if call[..end]
                    .trim_end()
                    .trim_end_matches(',')
                    .ends_with("\"\"")
                {
                    empty.push(call.lines().next().unwrap_or_default().to_owned());
                }
            }
        }
    }
    assert!(empty.is_empty(), "messages with an empty hint: {empty:?}");
}
