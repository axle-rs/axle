use std::process::ExitCode;

use axle_ui::{BOLD, DIM};
use serde_json::{Value, json};

const SITE: &str = "https://axlers.dev";
const SHOWN: usize = 8;

struct Page {
    path: &'static str,
    title: &'static str,
    description: &'static str,
    headings: &'static [&'static str],
    words: &'static str,
}

impl Page {
    fn is_message(&self) -> bool {
        self.path.starts_with("docs/messages/")
    }
}

include!(concat!(env!("OUT_DIR"), "/docs.rs"));

struct Found {
    page: &'static Page,
    score: usize,
    sections: Vec<&'static str>,
}

fn words(text: &str) -> Vec<String> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn mentions(text: &str, word: &str) -> bool {
    words(text).iter().any(|found| found.starts_with(word))
}

fn scored(page: &'static Page, query: &[String]) -> Option<Found> {
    let slug = page.path.rsplit('/').next().unwrap_or_default();
    let mut score = if words(page.title) == query || words(slug) == query {
        30
    } else {
        0
    };
    for word in query {
        let found = [
            (mentions(page.title, word), 8),
            (
                page.headings.iter().any(|heading| mentions(heading, word)),
                3,
            ),
            (mentions(page.description, word), 2),
            (mentions(page.path, word), 2),
            (
                page.words
                    .split(' ')
                    .any(|found| found.starts_with(word.as_str())),
                1,
            ),
        ];
        if found.iter().all(|(hit, _)| !hit) {
            return None;
        }
        score += found
            .iter()
            .filter(|(hit, _)| *hit)
            .map(|(_, weight)| weight)
            .sum::<usize>();
    }
    if page.is_message() {
        score /= 2;
    }
    let sections = page
        .headings
        .iter()
        .copied()
        .filter(|heading| query.iter().any(|word| mentions(heading, word)))
        .take(3)
        .collect();
    Some(Found {
        page,
        score,
        sections,
    })
}

fn search(query: &str) -> Vec<Found> {
    let query = words(query);
    let mut found: Vec<Found> = PAGES
        .iter()
        .filter_map(|page| scored(page, &query))
        .collect();
    found.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.page.title.cmp(b.page.title))
    });
    found.truncate(SHOWN);
    found
}

fn url(path: &str) -> String {
    format!("{SITE}/{path}/")
}

fn markdown(path: &str) -> String {
    format!("{SITE}/{path}.md")
}

fn anchor(heading: &str) -> String {
    let mut slug = String::new();
    for character in heading.to_lowercase().chars() {
        if character.is_alphanumeric() || character == '-' || character == '_' {
            slug.push(character);
        } else if character.is_whitespace() {
            slug.push('-');
        }
    }
    slug
}

fn report(query: &str, found: &[Found]) -> Value {
    let pages: Vec<Value> = found
        .iter()
        .map(|Found { page, sections, .. }| {
            let sections: Vec<Value> = sections
                .iter()
                .map(|heading| {
                    json!({ "title": heading, "url": format!("{}#{}", url(page.path), anchor(heading)) })
                })
                .collect();
            json!({
                "title": page.title,
                "description": page.description,
                "url": url(page.path),
                "markdown": markdown(page.path),
                "sections": sections,
            })
        })
        .collect();
    json!({
        "formatVersion": crate::FORMAT_VERSION,
        "query": query,
        "pages": pages,
    })
}

fn text(query: &str, found: &[Found]) -> String {
    let everything = format!("{SITE}/sitemap.md");
    if query.trim().is_empty() {
        return format!(
            "Axle's documentation is at {}, and every page is listed, as Markdown, at {everything}. Run axle docs with words to find the pages about them, such as axle docs remote cache.",
            url("docs")
        );
    }
    if found.is_empty() {
        return format!(
            "No page is about \"{}\". Every page is listed at {everything}.",
            query.trim()
        );
    }
    let mut lines = Vec::new();
    for Found { page, sections, .. } in found {
        lines.push(format!("{BOLD}{}{BOLD:#}  {}", page.title, url(page.path)));
        if !page.description.is_empty() {
            lines.push(format!("  {}", page.description));
        }
        for heading in sections {
            lines.push(format!(
                "  {DIM}{heading}:{DIM:#} {}#{}",
                url(page.path),
                anchor(heading)
            ));
        }
        lines.push(format!("  {DIM}Markdown:{DIM:#} {}", markdown(page.path)));
        lines.push(String::new());
    }
    lines.pop();
    lines.join("\n")
}

pub(crate) fn run(query: &[String], json: bool) -> ExitCode {
    let query = query.join(" ");
    let found = if query.trim().is_empty() {
        Vec::new()
    } else {
        search(&query)
    };
    if json {
        axle_ui::line(
            &serde_json::to_string_pretty(&report(&query, &found))
                .expect("a report always serializes to JSON"),
        );
    } else {
        axle_ui::line(&text(&query, &found));
    }
    ExitCode::SUCCESS
}
