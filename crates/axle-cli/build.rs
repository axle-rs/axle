use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use oxc::allocator::Allocator;
use oxc::codegen::Codegen;
use oxc::parser::Parser;
use oxc::semantic::SemanticBuilder;
use oxc::span::SourceType;
use oxc::transformer::{TransformOptions, Transformer};

const SCRIPTS: [(&str, &str); 6] = [
    ("form/src/form.ts", "form.js"),
    ("form/src/app.ts", "form-app.js"),
    ("graph/src/graph.ts", "graph.js"),
    ("graph/src/app.ts", "graph-app.js"),
    ("inspector/src/inspector.ts", "inspector.js"),
    ("inspector/src/app.ts", "inspector-app.js"),
];

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default());
    for (source, target) in SCRIPTS {
        let path = root.join(source);
        println!("cargo::rerun-if-changed={}", path.display());
        let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{source}: {error}"));
        fs::write(out.join(target), stripped(&path, &text))
            .unwrap_or_else(|error| panic!("{error}"));
    }
    let content = root.join("website/src/content/docs");
    println!("cargo::rerun-if-changed={}", content.display());
    let mut files = Vec::new();
    collect(&content.join("docs"), &mut files);
    files.sort();
    let mut code = String::from("static PAGES: &[Page] = &[\n");
    for file in files {
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        let Some(path) = page_path(&content, &file) else {
            continue;
        };
        let (title, description) = front_matter(&text);
        let headings = headings(&text);
        let words = words(&text);
        let _ = writeln!(
            code,
            "    Page {{ path: {path:?}, title: {title:?}, description: {description:?}, headings: &{headings:?}, words: {words:?} }},"
        );
    }
    code.push_str("];\n");
    fs::write(out.join("docs.rs"), code).unwrap_or_else(|error| panic!("{error}"));
}

fn stripped(path: &Path, text: &str) -> String {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, text, SourceType::ts()).parse();
    assert!(
        parsed.diagnostics.is_empty(),
        "{}: {:?}",
        path.display(),
        parsed.diagnostics
    );
    let mut program = parsed.program;
    let scoping = SemanticBuilder::new()
        .build(&program)
        .semantic
        .into_scoping();
    let transformed = Transformer::new(&allocator, path, &TransformOptions::default())
        .build_with_scoping(scoping, &mut program);
    assert!(
        transformed.diagnostics.is_empty(),
        "{}: {:?}",
        path.display(),
        transformed.diagnostics
    );
    Codegen::new().build(&program).code
}

fn collect(folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "md" || extension == "mdx")
        {
            files.push(path);
        }
    }
}

fn page_path(content: &Path, file: &Path) -> Option<String> {
    let relative = file.strip_prefix(content).ok()?.with_extension("");
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    let parts = match parts.split_last() {
        Some((last, rest)) if last == "index" => rest.to_vec(),
        _ => parts,
    };
    Some(parts.join("/"))
}

fn front_matter(text: &str) -> (String, String) {
    let mut title = String::new();
    let mut description = String::new();
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (title, description);
    }
    for line in lines.take_while(|line| line.trim() != "---") {
        if let Some(value) = line.strip_prefix("title:") {
            title = unquoted(value);
        } else if let Some(value) = line.strip_prefix("description:") {
            description = unquoted(value);
        }
    }
    (title, description)
}

fn unquoted(value: &str) -> String {
    let value = value.trim();
    if let Some(inner) = value
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    {
        return inner.replace("''", "'");
    }
    if let Some(inner) = value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        return inner.replace("\\\"", "\"").replace("\\\\", "\\");
    }
    value.to_owned()
}

fn words(text: &str) -> String {
    let body = text
        .strip_prefix("---")
        .and_then(|rest| rest.split_once("\n---"))
        .map_or(text, |(_, body)| body);
    let mut found: Vec<String> = body
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| word.chars().count() > 2)
        .map(str::to_lowercase)
        .collect();
    found.sort();
    found.dedup();
    found.join(" ")
}

fn headings(text: &str) -> Vec<String> {
    let mut fence: Option<&str> = None;
    let mut found = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"]
            .into_iter()
            .find(|marker| trimmed.starts_with(marker));
        match (fence, marker) {
            (Some(open), Some(marker)) if open == marker => fence = None,
            (None, Some(marker)) => fence = Some(marker),
            (None, None) => {
                if let Some(heading) = line
                    .strip_prefix("## ")
                    .or_else(|| line.strip_prefix("### "))
                {
                    found.push(heading.trim().to_owned());
                }
            }
            _ => {}
        }
    }
    found
}
