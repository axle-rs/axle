use std::collections::{BTreeSet, HashSet};

use axle_lockfiles::{Error, Importer};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstObject, CstObjectProp, CstRootNode};

const WORKSPACE: &str = "@workspace:";
const DEV: &str = "devDependencies";

#[derive(Debug, PartialEq, Eq)]
pub struct Manifest {
    pub text: String,
    pub dev: BTreeSet<String>,
}

pub fn production_manifest(text: &str) -> Result<Manifest, Error> {
    let root = parsed(text.strip_prefix('\u{feff}').unwrap_or(text))?;
    let names = |field: &str| -> BTreeSet<String> {
        member(&root, field).map_or_default(|found| found.properties().iter().map(name).collect())
    };
    let installed: BTreeSet<String> = names("dependencies")
        .into_iter()
        .chain(names("optionalDependencies"))
        .collect();
    let dev = names(DEV).difference(&installed).cloned().collect();
    if let Some(property) = root.object_value().and_then(|object| object.get(DEV)) {
        property.remove();
    }
    Ok(Manifest {
        text: root.to_string(),
        dev,
    })
}

pub fn production_lockfile(
    file: &str,
    text: &str,
    importers: &[Importer<'_>],
) -> Result<String, Error> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let installed = match file {
        "pnpm-lock.yaml" | "aube-lock.yaml" | "nub.lock" => {
            let (before, main) = axle_lockfiles::last_document(text);
            format!("{before}{}", pnpm_installed(main))
        }
        "package-lock.json" => without_dev(text, "packages", |key| !key.contains("node_modules/"))?,
        "yarn.lock" if !axle_lockfiles::yarn_classic(text) => yarn_installed(text, importers),
        "bun.lock" => without_dev(text, "workspaces", |_| true)?,
        _ => text.to_owned(),
    };
    trimmed(file, &installed, importers)
}

pub fn trimmed(file: &str, text: &str, importers: &[Importer<'_>]) -> Result<String, Error> {
    let lockfile = axle_lockfiles::read(file, text, importers)?;
    let mut uses: BTreeSet<String> = lockfile.uses.into_iter().flatten().collect();
    let patches: Vec<String> = uses.iter().filter_map(|used| patched(used)).collect();
    uses.extend(patches);
    let folders: BTreeSet<&str> = importers
        .iter()
        .map(|importer| axle_paths::prefix(importer.path))
        .collect();
    let kept = Kept { uses, folders };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match file {
        "pnpm-lock.yaml" | "aube-lock.yaml" | "nub.lock" => {
            let (before, main) = axle_lockfiles::last_document(text);
            Ok(format!("{before}{}", pnpm(main, &kept)))
        }
        "package-lock.json" => npm(text, &kept),
        "yarn.lock" => Ok(yarn(text, &kept)),
        "bun.lock" => bun(text, &kept),
        _ => Err(Error::Binary),
    }
}

struct Kept<'a> {
    uses: BTreeSet<String>,
    folders: BTreeSet<&'a str>,
}

impl Kept<'_> {
    fn folder(&self, folder: &str) -> bool {
        let folder = folder.trim_start_matches("./");
        self.folders
            .contains(if folder == "." { "" } else { folder })
    }

    fn workspace(&self, identity: &str) -> Option<bool> {
        identity
            .split_once(WORKSPACE)
            .map(|(_, folder)| self.folder(folder))
    }
}

fn pnpm(text: &str, kept: &Kept<'_>) -> String {
    let packages: BTreeSet<&str> = kept.uses.iter().map(|key| peerless(key)).collect();
    let mut result = String::with_capacity(text.len());
    let mut section = "";
    let mut keeping = true;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end();
        let indent = line.len() - line.trim_start().len();
        if indent == 0 && !content.is_empty() {
            section = content.strip_suffix(':').unwrap_or("");
            keeping = true;
        } else if indent == 2 && !content.is_empty() && !content.trim_start().starts_with(':') {
            let content = content.trim_start();
            let key = key(content.strip_prefix("? ").unwrap_or(content));
            keeping = match section {
                "importers" => kept.folder(key),
                "packages" => packages.contains(peerless(key.trim_start_matches('/'))),
                "snapshots" => kept.uses.contains(key),
                _ => true,
            };
        }
        if keeping {
            result.push_str(line);
        }
    }
    result
}

fn pnpm_installed(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut importers = false;
    let mut dropping = false;
    let mut importer = None;
    for line in text.split_inclusive('\n') {
        let content = line.trim();
        let indent = line.len() - line.trim_start().len();
        if content.is_empty() || indent <= 2 {
            result.push_str(&emptied(importer.take()));
        }
        if !content.is_empty() {
            if indent == 0 {
                importers = content == "importers:";
            }
            if indent <= 4 {
                dropping = importers && indent == 4 && content == "devDependencies:";
            }
            if importers && indent == 2 && content.ends_with(':') {
                importer = Some(line);
                continue;
            }
            if !dropping && let Some(header) = importer.take() {
                result.push_str(header);
            }
        }
        if !dropping || content.is_empty() {
            result.push_str(line);
        }
    }
    result.push_str(&emptied(importer));
    result
}

fn emptied(importer: Option<&str>) -> String {
    importer.map_or_else(String::new, |header| {
        format!("{} {{}}\n", header.trim_end())
    })
}

fn without_dev(text: &str, field: &str, workspace: impl Fn(&str) -> bool) -> Result<String, Error> {
    let root = parsed(text)?;
    if let Some(entries) = member(&root, field) {
        for property in entries.properties() {
            if workspace(&name(&property))
                && let Some(dev) = property
                    .value()
                    .and_then(|value| value.as_object())
                    .and_then(|entry| entry.get(DEV))
            {
                dev.remove();
            }
        }
    }
    Ok(root.to_string())
}

fn yarn_installed(text: &str, importers: &[Importer<'_>]) -> String {
    let mut result = String::with_capacity(text.len());
    for block in blocks(text) {
        let installed = field(block, "resolution").and_then(|resolution| {
            let (_, folder) = resolution.split_once(WORKSPACE)?;
            let folder = if folder == "." { "" } else { folder };
            importers
                .iter()
                .find(|importer| axle_paths::prefix(importer.path) == folder)
        });
        let Some(importer) = installed else {
            result.push_str(block);
            continue;
        };
        let names: BTreeSet<&str> = importer
            .ranges
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        let mut listing = false;
        let mut dropping = false;
        let mut section = None;
        for line in block.split_inclusive('\n') {
            let content = line.trim();
            let indent = line.len() - line.trim_start().len();
            if indent == 2 && !content.is_empty() {
                listing = matches!(content, "dependencies:" | "dependenciesMeta:");
                dropping = false;
                section = listing.then_some(line);
                if listing {
                    continue;
                }
            } else if indent == 4 && listing {
                dropping = !names.contains(axle_lockfiles::descriptor_name(key(content)));
                if !dropping && let Some(header) = section.take() {
                    result.push_str(header);
                }
            }
            if !dropping || content.is_empty() {
                result.push_str(line);
            }
        }
    }
    result
}

fn key(line: &str) -> &str {
    if let Some(quote) = line
        .chars()
        .next()
        .filter(|first| ['\'', '"'].contains(first))
    {
        return line[1..].split(quote).next().unwrap_or_default();
    }
    line.strip_suffix(':')
        .or_else(|| line.split_once(": ").map(|(key, _)| key))
        .unwrap_or(line)
}

fn peerless(key: &str) -> &str {
    key.split('(').next().unwrap_or(key)
}

fn npm(text: &str, kept: &Kept<'_>) -> Result<String, Error> {
    let root = parsed(text)?;
    if let Some(packages) = member(&root, "packages") {
        let mut reached = HashSet::new();
        for property in packages.properties() {
            let key = name(&property);
            let entry = property.value().and_then(|value| value.as_object());
            let field = |name: &str| entry.as_ref()?.get(name)?.value();
            let text = |name: &str| {
                field(name)
                    .and_then(|value| value.as_string_lit())
                    .and_then(|value| value.decoded_value().ok())
                    .unwrap_or_default()
            };
            let link = field("link")
                .and_then(|value| value.as_boolean_lit())
                .is_some_and(|value| value.value());
            let keep = if key.is_empty() || kept.folder(&key) {
                true
            } else if link {
                kept.folder(&text("resolved"))
            } else {
                key.rsplit_once("node_modules/")
                    .is_some_and(|(parent, name)| {
                        let parent = parent.trim_end_matches('/');
                        (parent.is_empty() || reached.contains(parent) || kept.folder(parent))
                            && kept.uses.contains(&format!("{name}@{}", text("version")))
                    })
            };
            if keep {
                reached.insert(key);
            } else {
                property.remove();
            }
        }
    }
    if let Some(dependencies) = member(&root, "dependencies") {
        for property in dependencies.properties() {
            let version = property
                .value()
                .and_then(|value| value.as_object())
                .and_then(|entry| entry.get("version"))
                .and_then(|version| version.value())
                .and_then(|value| value.as_string_lit())
                .and_then(|value| value.decoded_value().ok())
                .unwrap_or_default();
            let keep = match version.strip_prefix("file:") {
                Some(folder) => kept.folder(folder),
                None => kept
                    .uses
                    .contains(&format!("{}@{version}", name(&property))),
            };
            if !keep {
                property.remove();
            }
        }
    }
    Ok(root.to_string())
}

fn yarn(text: &str, kept: &Kept<'_>) -> String {
    let mut result = String::with_capacity(text.len());
    for block in blocks(text) {
        if keeps(block, kept) {
            result.push_str(block);
        }
    }
    result
}

fn blocks(text: &str) -> Vec<&str> {
    let mut blocks = Vec::new();
    let mut start = 0;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let header = !line.starts_with([' ', '\t', '\n', '\r', '#']);
        if header && offset > start {
            blocks.push(&text[start..offset]);
            start = offset;
        }
        offset += line.len();
    }
    blocks.push(&text[start..]);
    blocks
}

fn keeps(block: &str, kept: &Kept<'_>) -> bool {
    let mut lines = block.lines();
    let Some(header) = lines.next() else {
        return true;
    };
    if header.starts_with('#') || header.trim().is_empty() || header.starts_with("__metadata") {
        return true;
    }
    if let Some(resolution) = field(block, "resolution") {
        return kept.workspace(&resolution).unwrap_or_else(|| {
            kept.uses.contains(&resolution)
                || patched(&resolution).is_some_and(|base| kept.uses.contains(&base))
        });
    }
    let Some(version) = field(block, "version") else {
        return true;
    };
    let resolved = field(block, "resolved");
    header
        .trim_end_matches(':')
        .split(", ")
        .map(|descriptor| descriptor.trim_matches('"'))
        .any(|descriptor| {
            let name = axle_lockfiles::descriptor_name(descriptor);
            [Some(&version), resolved.as_ref()]
                .into_iter()
                .flatten()
                .any(|pinned| kept.uses.contains(&format!("{name}@{pinned}")))
        })
}

fn field(block: &str, name: &str) -> Option<String> {
    block.lines().find_map(|line| {
        let line = line.strip_prefix("  ")?;
        if line.starts_with(' ') {
            return None;
        }
        let rest = line.strip_prefix(name)?;
        let rest = rest.strip_prefix(':').unwrap_or(rest);
        Some(rest.trim().trim_matches('"').to_owned())
    })
}

fn patched(resolution: &str) -> Option<String> {
    let (_, inner) = resolution.split_once("@patch:")?;
    decoded(inner.split('#').next()?)
}

fn decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        if first == b'%' {
            let hex = std::str::from_utf8(after.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            rest = &after[2..];
        } else {
            bytes.push(first);
            rest = after;
        }
    }
    String::from_utf8(bytes).ok()
}

fn bun(text: &str, kept: &Kept<'_>) -> Result<String, Error> {
    let root = parsed(text)?;
    if let Some(workspaces) = member(&root, "workspaces") {
        for property in workspaces.properties() {
            if !kept.folder(&name(&property)) {
                property.remove();
            }
        }
    }
    if let Some(packages) = member(&root, "packages") {
        let mut reached = HashSet::new();
        for property in packages.properties() {
            let key = name(&property);
            let identity = property
                .value()
                .and_then(|value| value.as_array())
                .and_then(|entry| entry.elements().into_iter().next())
                .and_then(|first| first.as_string_lit())
                .and_then(|first| first.decoded_value().ok())
                .unwrap_or_default();
            let parent = parent(&key);
            let keep = parent.is_none_or(|parent| reached.contains(parent))
                && kept
                    .workspace(&identity)
                    .unwrap_or_else(|| kept.uses.contains(&identity));
            if keep {
                reached.insert(key.clone());
            } else {
                property.remove();
            }
        }
    }
    Ok(root.to_string())
}

fn parent(key: &str) -> Option<&str> {
    let names = axle_lockfiles::nested(key);
    let last = names.last()?;
    (names.len() > 1).then(|| &key[..key.len() - last.len() - 1])
}

fn parsed(text: &str) -> Result<CstRootNode, Error> {
    let root = CstRootNode::parse(text, &ParseOptions::default())
        .map_err(|error| Error::Parse(error.kind().to_string()))?;
    if root.object_value().is_none() {
        return Err(Error::Parse("the file must hold one object".to_owned()));
    }
    Ok(root)
}

fn member(root: &CstRootNode, field: &str) -> Option<CstObject> {
    root.object_value()?.get(field)?.value()?.as_object()
}

fn name(property: &CstObjectProp) -> String {
    property
        .name()
        .and_then(|name| name.decoded_value().ok())
        .unwrap_or_default()
}
