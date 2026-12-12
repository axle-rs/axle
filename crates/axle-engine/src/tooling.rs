use std::fs;
use std::path::{Path, PathBuf};

use axle_repository::{PackageManager, Workspace};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstObject, CstObjectProp, CstRootNode};
use serde_json::{Value, json};

use crate::failed::Failed;

pub(crate) const SCOPE: &str = "@repo";
pub(crate) const LINK: &str = "workspace:*";
const LOOSE_LINK: &str = "*";
const PACKAGE_JSON: &str = "package.json";
const PACKAGES: &str = "packages";
const ESLINT_FILES: [&str; 4] = [
    "eslint.config.mjs",
    "eslint.config.js",
    "eslint.config.cjs",
    "eslint.config.ts",
];
const OXLINT_FILES: [&str; 3] = ["oxlint.config.ts", "oxlint.config.mts", ".oxlintrc.json"];
const OXLINT_TOOLS: [&str; 2] = ["oxlint", "oxlint-tsgolint"];
const OXLINT_IN_ESLINT: &str = "eslint-plugin-oxlint";
const ESLINT_ONLY: &str = "export default []\n";
const GITIGNORE: &str = ".gitignore";
const BIOME_INCLUDES: [&str; 5] = [
    "**",
    "!**/dist",
    "!**/build",
    "!**/coverage",
    "!**/storybook-static",
];
const INDENT: usize = 4;
const WIDTH: usize = 100;
const STRINGIFIED: [&str; 3] = ["package.json", "package-lock.json", "composer.json"];

#[derive(Debug)]
pub(crate) struct Stack {
    name: &'static str,
    dependency: &'static str,
    outputs: &'static [&'static str],
    oxlint: &'static [(&'static str, &'static str)],
    eslint: &'static [(&'static str, &'static str)],
    biome: &'static [(&'static str, &'static str)],
}

const STACKS: [Stack; 8] = [
    Stack {
        name: "next",
        dependency: "next",
        outputs: &[".next", "out"],
        oxlint: &[],
        eslint: &[],
        biome: &[],
    },
    Stack {
        name: "nuxt",
        dependency: "nuxt",
        outputs: &[".nuxt", ".output"],
        oxlint: &[],
        eslint: &[],
        biome: &[],
    },
    Stack {
        name: "svelte-kit",
        dependency: "@sveltejs/kit",
        outputs: &[".svelte-kit"],
        oxlint: &[("unicorn/no-empty-file", "'off'")],
        eslint: &[],
        biome: &[],
    },
    Stack {
        name: "angular",
        dependency: "@angular/core",
        outputs: &[".angular"],
        oxlint: &[],
        eslint: &[],
        biome: &[],
    },
    Stack {
        name: "expo",
        dependency: "expo",
        outputs: &[".expo"],
        oxlint: &[("no-unused-vars", "['error', { ignoreRestSiblings: true }]")],
        eslint: &[("@typescript-eslint/no-require-imports", "'off'")],
        biome: &[("correctness", "noReactNativeRawText")],
    },
    Stack {
        name: "astro",
        dependency: "astro",
        outputs: &[".astro"],
        oxlint: &[],
        eslint: &[],
        biome: &[],
    },
    Stack {
        name: "react-router",
        dependency: "@react-router/dev",
        outputs: &[".react-router"],
        oxlint: &[("no-empty-pattern", "'off'")],
        eslint: &[("no-empty-pattern", "'off'")],
        biome: &[("correctness", "noEmptyPattern")],
    },
    Stack {
        name: "nestjs",
        dependency: "@nestjs/core",
        outputs: &[],
        oxlint: &[],
        eslint: &[],
        biome: &[("style", "useImportType")],
    },
];

impl Stack {
    fn of(folder: &Path) -> Option<&'static Self> {
        let manifest: Value = fs::read_to_string(folder.join(PACKAGE_JSON))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        STACKS.iter().find(|stack| {
            ["dependencies", "devDependencies"]
                .iter()
                .any(|section| manifest[section].get(stack.dependency).is_some())
        })
    }

    const fn adds_to(&self, tool: Tool) -> bool {
        match tool {
            Tool::Eslint => !self.outputs.is_empty() || !self.eslint.is_empty(),
            Tool::Oxlint => !self.oxlint.is_empty(),
            Tool::Biome => !self.outputs.is_empty() || !self.biome.is_empty(),
            Tool::Typescript | Tool::Prettier | Tool::Oxfmt => false,
        }
    }

    fn file(&self, tool: Tool, name: &str, base: &str) -> (String, String) {
        let rules = |indent: &str, rules: &[(&str, &str)]| -> String {
            rules
                .iter()
                .map(|(rule, value)| format!("{indent}'{rule}': {value},\n"))
                .collect::<Vec<_>>()
                .concat()
        };
        match tool {
            Tool::Oxlint => (
                format!("{}.mjs", self.name),
                format!(
                    "import base from '{name}'\n\nexport default {{\n    ...base,\n    rules: {{\n        ...base.rules,\n{}    }},\n}}\n",
                    rules("        ", self.oxlint)
                ),
            ),
            Tool::Biome => {
                let mut config = json!({ "extends": [base] });
                if !self.outputs.is_empty() {
                    let includes: Vec<String> = BIOME_INCLUDES
                        .iter()
                        .map(|pattern| (*pattern).to_owned())
                        .chain(self.outputs.iter().map(|folder| format!("!**/{folder}")))
                        .collect();
                    config["files"] = json!({ "includes": includes });
                }
                for (group, rule) in self.biome {
                    config["linter"]["rules"][group][rule] = json!("off");
                }
                (format!("{}.json", self.name), pretty(&config))
            }
            _ => {
                let mut imports = vec!["defineConfig"];
                let mut entries = vec!["    base,\n".to_owned()];
                if !self.outputs.is_empty() {
                    imports.push("globalIgnores");
                    let folders: Vec<String> = self
                        .outputs
                        .iter()
                        .map(|folder| format!("'{folder}/'"))
                        .collect();
                    entries.push(format!("    globalIgnores([{}]),\n", folders.join(", ")));
                }
                if !self.eslint.is_empty() {
                    entries.push(format!(
                        "    {{\n        rules: {{\n{}        }},\n    }},\n",
                        rules("            ", self.eslint)
                    ));
                }
                (
                    format!("{}.mjs", self.name),
                    format!(
                        "import {{ {} }} from 'eslint/config'\nimport base from '{name}'\n\nexport default defineConfig([\n{}])\n",
                        imports.join(", "),
                        entries.concat()
                    ),
                )
            }
        }
    }

    fn exported(&self, tool: Tool, name: &str, package: &Path) -> Result<bool, Failed> {
        if !self.adds_to(tool) {
            return Ok(false);
        }
        let manifest_file = package.join(PACKAGE_JSON);
        let manifest: Value = fs::read_to_string(&manifest_file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let key = format!("./{}", self.name);
        let exports = &manifest["exports"];
        if exports.get(&key).is_some() {
            return Ok(true);
        }
        let base_key = if tool == Tool::Biome { "./biome" } else { "." };
        let Some(base) = exports.get(base_key) else {
            return Ok(false);
        };
        let base_file = base
            .as_str()
            .or_else(|| base["default"].as_str())
            .unwrap_or("./biome.json");
        let (file, text) = self.file(tool, name, base_file);
        let path = package.join(&file);
        if !path.exists() {
            write(&path, &text)?;
        }
        let target = format!("./{file}");
        let entry = match base.as_object() {
            Some(fields) => CstInputValue::Object(
                fields
                    .iter()
                    .map(|(field, value)| {
                        let value = if field == "types" {
                            value.as_str().unwrap_or_default().to_owned()
                        } else {
                            target.clone()
                        };
                        (field.clone(), CstInputValue::String(value))
                    })
                    .collect(),
            ),
            None => CstInputValue::String(target),
        };
        edit(&manifest_file, |root| {
            if let Some(exports) = root.object_value("exports") {
                exports.append(&key, entry);
            }
        })?;
        Ok(true)
    }
}

fn depth(root: &Path, folder: &Path) -> usize {
    folder
        .strip_prefix(root)
        .map_or(0, |path| path.components().count())
}

fn ignored_at_the_root(root: &Path, folder: &Path) -> Result<(), Failed> {
    let own = folder.join(GITIGNORE);
    let Ok(text) = fs::read_to_string(&own) else {
        return Ok(());
    };
    let relative = folder.strip_prefix(root).map_or_else(
        |_| String::new(),
        |path| path.to_string_lossy().replace('\\', "/"),
    );
    let shared_file = root.join(GITIGNORE);
    let mut shared = fs::read_to_string(&shared_file).unwrap_or_default();
    let plain = |line: &str| line.trim_start_matches('!').trim_matches('/').to_owned();
    let mut known: Vec<String> = shared
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect();
    let mut added = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (negated, body) = line
            .strip_prefix('!')
            .map_or((false, line), |body| (true, body));
        let everywhere = known.iter().any(|known| {
            !known.starts_with(['/', '!'])
                && !known.trim_end_matches('/').contains('/')
                && plain(known) == plain(body)
        });
        if everywhere && !negated {
            continue;
        }
        let anchored = body.starts_with('/') || body.trim_end_matches('/').contains('/');
        let mut entry = if anchored && !relative.is_empty() {
            format!("/{relative}/{}", body.trim_start_matches('/'))
        } else {
            body.to_owned()
        };
        if negated {
            entry.insert(0, '!');
        }
        if !known.contains(&entry) {
            known.push(entry.clone());
            added.push(entry);
        }
    }
    if !added.is_empty() {
        let newline = if shared.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        if !shared.is_empty() && !shared.ends_with('\n') {
            shared.push_str(newline);
        }
        if !shared.is_empty() {
            shared.push_str(newline);
        }
        shared.push_str(&added.join(newline));
        shared.push_str(newline);
        write(&shared_file, &shared)?;
    }
    let kept: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| KEPT_IN_FOLDER.contains(line))
        .collect();
    if kept.is_empty() {
        remove(&own)
    } else {
        write(&own, &format!("{}\n", kept.join("\n")))
    }
}

const KEPT_IN_FOLDER: [&str; 1] = ["expo-env.d.ts"];

const PRETTIER_PLUGINS: [(&str, &str, &str); 2] = [
    ("svelte-kit", "prettier-plugin-svelte", "svelte"),
    ("astro", "prettier-plugin-astro", "astro"),
];

pub(crate) const VERSIONS: [(&str, &str); 6] = [
    ("@biomejs/biome", "^2.6.10"),
    ("prettier", "^3.10.2"),
    ("prettier-plugin-astro", "^1.1.2"),
    ("prettier-plugin-svelte", "^4.2.0"),
    ("oxfmt", "^0.81.0"),
    ("typescript", "~6.0.3"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Linter {
    OxlintAndEslint,
    Oxlint,
    Eslint,
    Biome,
    None,
}

impl Linter {
    pub const ALL: [Self; 5] = [
        Self::OxlintAndEslint,
        Self::Oxlint,
        Self::Eslint,
        Self::Biome,
        Self::None,
    ];

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::OxlintAndEslint => "Oxlint and ESLint",
            Self::Oxlint => "Oxlint",
            Self::Eslint => "ESLint",
            Self::Biome => "Biome",
            Self::None => "None",
        }
    }

    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::OxlintAndEslint => "Oxlint's fast rules, then ESLint for the rest",
            Self::Oxlint => "the fastest, with the most common rules",
            Self::Eslint => "the most plugins and framework rules",
            Self::Biome => "lints and formats with one tool",
            Self::None => "add one later",
        }
    }

    const fn oxlint(self) -> bool {
        matches!(self, Self::OxlintAndEslint | Self::Oxlint)
    }

    const fn eslint(self) -> bool {
        matches!(self, Self::OxlintAndEslint | Self::Eslint)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formatter {
    Prettier,
    Oxfmt,
    None,
}

impl Formatter {
    pub const ALL: [Self; 3] = [Self::Prettier, Self::Oxfmt, Self::None];

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Prettier => "Prettier",
            Self::Oxfmt => "Oxfmt",
            Self::None => "None",
        }
    }

    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Prettier => "the most used, with plugins for every language",
            Self::Oxfmt => "Prettier's output, many times faster",
            Self::None => "add one later",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Typescript,
    Eslint,
    Oxlint,
    Biome,
    Prettier,
    Oxfmt,
}

impl Tool {
    const ALL: [Self; 6] = [
        Self::Typescript,
        Self::Eslint,
        Self::Oxlint,
        Self::Biome,
        Self::Prettier,
        Self::Oxfmt,
    ];

    const fn folder(self) -> &'static str {
        match self {
            Self::Typescript => "typescript-config",
            Self::Eslint => "eslint-config",
            Self::Oxlint => "oxlint-config",
            Self::Biome => "biome-config",
            Self::Prettier => "prettier-config",
            Self::Oxfmt => "oxfmt-config",
        }
    }

    const fn title(self) -> &'static str {
        match self {
            Self::Typescript => "TypeScript",
            Self::Eslint => "ESLint",
            Self::Oxlint => "Oxlint",
            Self::Biome => "Biome",
            Self::Prettier => "Prettier",
            Self::Oxfmt => "Oxfmt",
        }
    }

    const fn program(self) -> &'static str {
        match self {
            Self::Typescript => "typescript",
            Self::Eslint => "eslint",
            Self::Oxlint => "oxlint",
            Self::Biome => "@biomejs/biome",
            Self::Prettier => "prettier",
            Self::Oxfmt => "oxfmt",
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Shared {
    found: Vec<(Tool, String, PathBuf)>,
}

impl Shared {
    fn name(&self, tool: Tool) -> Option<&str> {
        self.found
            .iter()
            .find(|(found, _, _)| *found == tool)
            .map(|(_, name, _)| name.as_str())
    }

    fn with(root: &Path, tools: &[Tool]) -> Self {
        Self {
            found: tools
                .iter()
                .map(|tool| {
                    (
                        *tool,
                        format!("{SCOPE}/{}", tool.folder()),
                        root.join(PACKAGES).join(tool.folder()),
                    )
                })
                .collect(),
        }
    }

    fn config(&self, tool: Tool, stack: Option<&Stack>) -> Result<Option<String>, Failed> {
        let Some((_, name, folder)) = self.found.iter().find(|(found, _, _)| *found == tool) else {
            return Ok(None);
        };
        match stack {
            Some(stack) if stack.exported(tool, name, folder)? => {
                Ok(Some(format!("{name}/{}", stack.name)))
            }
            _ if tool == Tool::Biome => Ok(Some(format!("{name}/biome"))),
            _ => Ok(Some(name.clone())),
        }
    }

    #[must_use]
    pub fn linter(&self) -> Linter {
        let has = |tool| self.name(tool).is_some();
        match (has(Tool::Biome), has(Tool::Oxlint), has(Tool::Eslint)) {
            (true, _, _) => Linter::Biome,
            (false, true, true) => Linter::OxlintAndEslint,
            (false, true, false) => Linter::Oxlint,
            (false, false, true) => Linter::Eslint,
            (false, false, false) => Linter::None,
        }
    }

    #[must_use]
    pub fn of(workspace: &Workspace) -> Self {
        let found = Tool::ALL
            .into_iter()
            .filter_map(|tool| {
                workspace
                    .packages
                    .iter()
                    .find(|package| {
                        package.name == tool.folder()
                            || package
                                .name
                                .strip_suffix(tool.folder())
                                .is_some_and(|scope| scope.ends_with('/'))
                    })
                    .map(|package| {
                        (
                            tool,
                            package.name.clone(),
                            workspace.root.join(package.path.as_str()),
                        )
                    })
            })
            .collect();
        Self { found }
    }

    pub(crate) fn folders(&self) -> impl Iterator<Item = &Path> {
        self.found.iter().map(|(_, _, folder)| folder.as_path())
    }

    #[must_use]
    pub(crate) fn moved(&self, from: &Path, to: &Path) -> Self {
        Self {
            found: self
                .found
                .iter()
                .map(|(tool, name, folder)| {
                    let inside = folder.strip_prefix(from).unwrap_or(folder);
                    (*tool, name.clone(), to.join(inside))
                })
                .collect(),
        }
    }

    #[must_use]
    pub fn typescript(&self) -> Option<&str> {
        self.name(Tool::Typescript)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }
}

#[derive(Debug, Default)]
pub struct Linked {
    pub files: Vec<(&'static str, String)>,
    pub scripts: Vec<(&'static str, String)>,
    pub links: Vec<String>,
    pub tools: Vec<&'static str>,
    pub kept: Vec<String>,
}

impl Linked {
    fn file(
        &mut self,
        shared: &Shared,
        tool: Tool,
        project: Option<&Path>,
        file: &'static str,
        text: impl FnOnce(&str) -> String,
    ) -> Result<bool, Failed> {
        if let Some(folder) = project
            && let Some(own) = own_configs(file)
                .iter()
                .find(|own| folder.join(own).is_file())
        {
            let extended = shared.name(tool).is_some_and(|name| {
                fs::read_to_string(folder.join(own)).is_ok_and(|text| text.contains(name))
            });
            if !extended {
                self.kept.push((*own).to_owned());
            }
            return Ok(extended);
        }
        let stack = project.and_then(Stack::of);
        if let Some(config) = shared.config(tool, stack)? {
            self.files.push((file, text(&config)));
        }
        Ok(true)
    }
}

pub fn linked(
    shared: &Shared,
    typescript: bool,
    project: Option<&Path>,
    depth: usize,
) -> Result<Linked, Failed> {
    let mut linked = Linked::default();
    let mut lint = Vec::new();
    if let Some(name) = shared.name(Tool::Oxlint) {
        let used = linked.file(shared, Tool::Oxlint, project, "oxlint.config.mts", |config| {
            format!(
                "import shared from '{config}'\nimport {{ defineConfig }} from 'oxlint'\n\nexport default defineConfig({{\n    extends: [shared],\n}})\n"
            )
        })?;
        if used {
            linked.links.push(name.to_owned());
        }
        linked.tools.push(Tool::Oxlint.program());
        lint.push("oxlint");
    }
    if let Some(name) = shared.name(Tool::Eslint) {
        if linked.file(
            shared,
            Tool::Eslint,
            project,
            "eslint.config.mjs",
            |config| format!("export {{ default }} from '{config}'\n"),
        )? {
            linked.links.push(name.to_owned());
        }
        linked.tools.push(Tool::Eslint.program());
        lint.push("eslint .");
    }
    if let Some(name) = shared.name(Tool::Biome) {
        if linked.file(shared, Tool::Biome, project, "biome.json", |config| {
            pretty(&json!({ "extends": [config] }))
        })? {
            linked.links.push(name.to_owned());
        }
        linked.tools.push(Tool::Biome.program());
        lint.push("biome lint");
        linked
            .scripts
            .push(("format", "biome format --write".to_owned()));
    }
    if !lint.is_empty() {
        linked.scripts.insert(0, ("lint", lint.join(" && ")));
    }
    if let Some(name) = shared.name(Tool::Prettier) {
        let plugin = project.and_then(Stack::of).and_then(|stack| {
            PRETTIER_PLUGINS
                .iter()
                .find(|(found, _, _)| *found == stack.name)
        });
        let used = linked.file(
            shared,
            Tool::Prettier,
            project,
            "prettier.config.mjs",
            |config| match plugin {
                Some((_, plugin, parser)) => format!(
                    "import shared from '{config}'\n\n/** @type {{import('prettier').Config}} */\nexport default {{\n    ...shared,\n    plugins: ['{plugin}'],\n    overrides: [{{ files: '*.{parser}', options: {{ parser: '{parser}' }} }}],\n}}\n"
                ),
                None => format!("export {{ default }} from '{config}'\n"),
            },
        )?;
        linked.tools.push(Tool::Prettier.program());
        if used {
            linked.links.push(name.to_owned());
            if let Some((_, plugin, _)) = plugin {
                linked.tools.push(plugin);
            }
        }
        linked.scripts.push((
            "format",
            format!(
                "prettier --write . --ignore-path {}{GITIGNORE} --ignore-path {GITIGNORE} --ignore-path .prettierignore",
                "../".repeat(depth)
            ),
        ));
    }
    if let Some(name) = shared.name(Tool::Oxfmt) {
        let used = linked.file(shared, Tool::Oxfmt, project, "oxfmt.config.mts", |config| {
            format!(
                "import shared from '{config}'\nimport {{ defineConfig }} from 'oxfmt'\n\nexport default defineConfig({{\n    ...shared,\n}})\n"
            )
        })?;
        if used {
            linked.links.push(name.to_owned());
        }
        linked.tools.push(Tool::Oxfmt.program());
        linked.scripts.push(("format", "oxfmt".to_owned()));
    }
    if typescript && let Some(name) = shared.name(Tool::Typescript) {
        linked.links.push(name.to_owned());
    }
    Ok(linked)
}

#[must_use]
pub fn link(manager: PackageManager, root: &Path) -> &'static str {
    let classic_yarn = manager == PackageManager::Yarn && !root.join(".yarnrc.yml").is_file();
    if manager == PackageManager::Npm || classic_yarn {
        LOOSE_LINK
    } else {
        LINK
    }
}

fn not_written(file: &Path, error: &std::io::Error) -> Failed {
    Failed::new(
        "file-not-written",
        &format!("couldn't write {}: {error}", file.display()),
        "Check that the folder can be written to, then run axle create again.",
    )
}

fn invalid(file: &Path, reason: &str) -> Failed {
    Failed::new(
        "file-has-a-mistake",
        &format!("{} in the template has a mistake: {reason}", file.display()),
        "Report it at github.com/axle-rs/axle/issues, naming the template.",
    )
}

pub(crate) fn pretty(value: &Value) -> String {
    laid_out(value, WIDTH)
}

pub(crate) fn json_file(file: &str, value: &Value) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    let width = if STRINGIFIED.contains(&name) {
        0
    } else {
        WIDTH
    };
    laid_out(value, width)
}

fn laid_out(value: &Value, width: usize) -> String {
    let mut text = printed(value, 0, 0, width);
    text.push('\n');
    text
}

fn printed(value: &Value, indent: usize, used: usize, width: usize) -> String {
    let inner = " ".repeat(indent + INDENT);
    match value {
        Value::Object(entries) if !entries.is_empty() => {
            let lines: Vec<String> = entries
                .iter()
                .map(|(key, value)| {
                    let key = Value::String(key.clone()).to_string();
                    let used = indent + INDENT + key.chars().count() + 2;
                    format!(
                        "{inner}{key}: {}",
                        printed(value, indent + INDENT, used, width)
                    )
                })
                .collect();
            format!("{{\n{}\n{}}}", lines.join(",\n"), " ".repeat(indent))
        }
        Value::Array(items) if !items.is_empty() => {
            let plain = items.iter().all(|item| match item {
                Value::Object(entries) => entries.is_empty(),
                Value::Array(items) => items.is_empty(),
                _ => true,
            });
            let line = format!(
                "[{}]",
                items
                    .iter()
                    .map(Value::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            if plain && used + line.chars().count() < width {
                return line;
            }
            let lines: Vec<String> = items
                .iter()
                .map(|item| {
                    let item = printed(item, indent + INDENT, indent + INDENT, width);
                    format!("{inner}{item}")
                })
                .collect();
            format!("[\n{}\n{}]", lines.join(",\n"), " ".repeat(indent))
        }
        _ => value.to_string(),
    }
}

fn write(file: &Path, text: &str) -> Result<(), Failed> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|error| not_written(parent, &error))?;
    }
    fs::write(file, text).map_err(|error| not_written(file, &error))
}

fn remove(path: &Path) -> Result<(), Failed> {
    let removed = if path.is_dir() {
        fs::remove_dir_all(path)
    } else if path.is_file() {
        fs::remove_file(path)
    } else {
        return Ok(());
    };
    removed.map_err(|error| not_written(path, &error))
}

fn edit(file: &Path, change: impl FnOnce(&CstObject)) -> Result<(), Failed> {
    let text = fs::read_to_string(file).map_err(|error| invalid(file, &error.to_string()))?;
    let root = CstRootNode::parse(&text, &ParseOptions::default())
        .map_err(|error| invalid(file, &error.kind().to_string()))?;
    let object = root
        .object_value()
        .ok_or_else(|| invalid(file, "it isn't a JSON object"))?;
    change(&object);
    write(file, &root.to_string())
}

fn key(property: &CstObjectProp) -> String {
    property
        .name()
        .and_then(|name| name.decoded_value().ok())
        .unwrap_or_default()
}

fn text(object: &CstObject, name: &str) -> Option<String> {
    object
        .get(name)?
        .value()?
        .as_string_lit()?
        .decoded_value()
        .ok()
}

fn put(object: &CstObject, name: &str, value: &str, sorted: bool) {
    let value = CstInputValue::String(value.to_owned());
    if let Some(property) = object.get(name) {
        property.set_value(value);
        return;
    }
    match object
        .properties()
        .iter()
        .position(|property| sorted && key(property).as_str() > name)
    {
        Some(index) => {
            object.insert(index, name, value);
        }
        None => {
            object.append(name, value);
        }
    }
}

fn take(object: &CstObject, name: &str) {
    if let Some(property) = object.get(name) {
        property.remove();
    }
}

fn empty(object: &CstObject) -> bool {
    object.properties().is_empty()
}

fn eslint_dependency(name: &str) -> bool {
    name == "eslint"
        || name == "typescript-eslint"
        || name == "globals"
        || name.starts_with("eslint-")
        || name.starts_with("@eslint/")
        || name.starts_with("@typescript-eslint/")
        || name.contains("/eslint-")
        || name.ends_with("/eslint-plugin")
}

fn projects(root: &Path) -> Vec<PathBuf> {
    let configs: Vec<&str> = Tool::ALL.iter().map(|tool| tool.folder()).collect();
    let mut found: Vec<PathBuf> = ["apps", PACKAGES]
        .iter()
        .filter_map(|group| fs::read_dir(root.join(group)).ok())
        .flat_map(|entries| entries.flatten().map(|entry| entry.path()))
        .filter(|folder| folder.join(PACKAGE_JSON).is_file())
        .filter(|folder| {
            !(folder.parent().and_then(Path::file_name) == Some(PACKAGES.as_ref())
                && folder
                    .file_name()
                    .is_some_and(|name| configs.contains(&name.to_string_lossy().as_ref())))
        })
        .collect();
    found.sort();
    found
}

fn lint_script(script: &str, linter: Linter) -> Option<String> {
    let mut parts: Vec<String> = script
        .split(" && ")
        .filter(|part| {
            let program = part.split_whitespace().next().unwrap_or_default();
            match program {
                "oxlint" => linter.oxlint(),
                "eslint" => linter.eslint(),
                _ => true,
            }
        })
        .map(str::to_owned)
        .collect();
    if linter == Linter::Biome {
        parts.push("biome lint".to_owned());
    }
    (!parts.is_empty()).then(|| parts.join(" && "))
}

fn config_package(root: &Path, tool: Tool, files: &[(&str, String)]) -> Result<(), Failed> {
    let folder = root.join(PACKAGES).join(tool.folder());
    for (file, text) in files {
        write(&folder.join(file), text)?;
    }
    write(
        &folder.join("README.md"),
        &format!(
            "# {SCOPE}/{}\n\nThe {} config the repository's packages extend.\n",
            tool.folder(),
            tool.title()
        ),
    )
}

fn package_json(tool: Tool, exports: &Value, development: &Value) -> String {
    json_file(
        PACKAGE_JSON,
        &json!({
            "name": format!("{SCOPE}/{}", tool.folder()),
            "version": "0.0.0",
            "private": true,
            "type": "module",
            "exports": exports,
            "devDependencies": development,
        }),
    )
}

pub(crate) fn version(tool: &str) -> &'static str {
    VERSIONS
        .iter()
        .find(|(name, _)| *name == tool)
        .map_or("latest", |(_, version)| version)
}

fn added_package(root: &Path, tool: Tool) -> Result<(), Failed> {
    let program = tool.program();
    let development = json!({ program: version(program) });
    match tool {
        Tool::Biome => config_package(
            root,
            tool,
            &[
                (
                    PACKAGE_JSON,
                    package_json(tool, &json!({ "./biome": "./biome.json" }), &development),
                ),
                (
                    "biome.json",
                    pretty(&json!({
                        "$schema": "https://biomejs.dev/schemas/2.6.10/schema.json",
                        "files": { "includes": BIOME_INCLUDES },
                        "formatter": { "indentStyle": "space", "indentWidth": 4, "lineWidth": 100 },
                        "javascript": {
                            "formatter": { "quoteStyle": "single", "semicolons": "asNeeded" },
                            "parser": { "unsafeParameterDecoratorsEnabled": true },
                        },
                        "linter": { "rules": { "preset": "recommended" } },
                        "css": { "parser": { "tailwindDirectives": true } },
                        "html": { "linter": { "enabled": false } },
                        "overrides": [{
                            "includes": ["**/*.vue", "**/*.svelte", "**/*.astro"],
                            "linter": { "rules": {
                                "style": { "useConst": "off", "useImportType": "off" },
                                "correctness": { "noUnusedVariables": "off", "noUnusedImports": "off" },
                            } },
                        }],
                    })),
                ),
            ],
        ),
        Tool::Prettier => config_package(
            root,
            tool,
            &[
                (PACKAGE_JSON, package_json(tool, &json!({ ".": "./index.mjs" }), &development)),
                (
                    "index.mjs",
                    "/** @type {import('prettier').Config} */\nexport default {\n    printWidth: 100,\n    tabWidth: 4,\n    semi: false,\n    singleQuote: true,\n}\n"
                        .to_owned(),
                ),
            ],
        ),
        Tool::Oxfmt => config_package(
            root,
            tool,
            &[
                (
                    PACKAGE_JSON,
                    package_json(
                        tool,
                        &json!({ ".": { "types": "./index.d.mts", "default": "./index.mjs" } }),
                        &development,
                    ),
                ),
                (
                    "index.mjs",
                    "export default {\n    printWidth: 100,\n    tabWidth: 4,\n    semi: false,\n    singleQuote: true,\n    sortPackageJson: false,\n}\n"
                        .to_owned(),
                ),
                (
                    "index.d.mts",
                    "import type { OxfmtConfig } from 'oxfmt'\n\ndeclare const config: OxfmtConfig\nexport default config\n"
                        .to_owned(),
                ),
            ],
        ),
        Tool::Typescript | Tool::Eslint | Tool::Oxlint => Ok(()),
    }
}

fn linked_into(
    folder: &Path,
    linked: &Linked,
    link: &str,
    ranges: &[(String, String)],
) -> Result<(), Failed> {
    for (file, text) in &linked.files {
        let path = folder.join(file);
        if !path.exists() {
            write(&path, text)?;
        }
    }
    edit(&folder.join(PACKAGE_JSON), |manifest| {
        let scripts = manifest.object_value_or_set("scripts");
        for (name, script) in &linked.scripts {
            put(&scripts, name, script, false);
        }
        let development = manifest.object_value_or_set("devDependencies");
        for name in &linked.links {
            put(&development, name, link, true);
        }
        for tool in &linked.tools {
            if development.get(tool).is_none() {
                let range = ranges
                    .iter()
                    .find(|(name, _)| name == tool)
                    .map_or_else(|| version(tool).to_owned(), |(_, range)| range.clone());
                put(&development, tool, &range, true);
            }
        }
    })
}

const fn own_configs(file: &str) -> &'static [&'static str] {
    match file.as_bytes() {
        b"eslint.config.mjs" => &ESLINT_FILES,
        b"oxlint.config.mts" => &OXLINT_FILES,
        b"prettier.config.mjs" => &[
            "prettier.config.mjs",
            "prettier.config.js",
            "prettier.config.cjs",
            "prettier.config.ts",
            ".prettierrc",
            ".prettierrc.json",
            ".prettierrc.yaml",
            ".prettierrc.yml",
            ".prettierrc.mjs",
            ".prettierrc.js",
        ],
        b"oxfmt.config.mts" => &[
            "oxfmt.config.ts",
            "oxfmt.config.mts",
            ".oxfmtrc.json",
            ".oxfmtrc.jsonc",
        ],
        b"biome.json" => &["biome.json", "biome.jsonc"],
        _ => &[],
    }
}

#[must_use]
pub fn ranges(workspace: &Workspace) -> Vec<(String, String)> {
    workspace
        .root_ranges
        .iter()
        .chain(
            workspace
                .packages
                .iter()
                .flat_map(|package| &package.ranges),
        )
        .filter(|(_, range)| !range.starts_with("workspace:"))
        .cloned()
        .collect()
}

#[derive(Debug)]
pub struct Linkable<'a> {
    pub root: &'a Path,
    pub manager: PackageManager,
    pub ranges: Vec<(String, String)>,
    pub shared: Shared,
}

impl<'a> Linkable<'a> {
    #[must_use]
    pub fn of(workspace: &'a Workspace) -> Self {
        Self {
            root: &workspace.root,
            manager: workspace.package_manager,
            ranges: ranges(workspace),
            shared: Shared::of(workspace),
        }
    }
}

pub fn link_project(
    linkable: &Linkable<'_>,
    folder: &Path,
    typescript: bool,
) -> Result<Vec<String>, Failed> {
    ignored_at_the_root(linkable.root, folder)?;
    let linked = linked(
        &linkable.shared,
        typescript,
        Some(folder),
        depth(linkable.root, folder),
    )?;
    linked_into(
        folder,
        &linked,
        link(linkable.manager, linkable.root),
        &linkable.ranges,
    )?;
    Ok(linked.kept)
}

pub fn without_linter(project: &Path, linter: Linter) -> Result<(), Failed> {
    if !linter.eslint() {
        for file in ESLINT_FILES {
            remove(&project.join(file))?;
        }
    }
    if !linter.oxlint() {
        for file in OXLINT_FILES {
            remove(&project.join(file))?;
        }
    }
    let eslint_config = format!("{SCOPE}/{}", Tool::Eslint.folder());
    let oxlint_config = format!("{SCOPE}/{}", Tool::Oxlint.folder());
    edit(&project.join(PACKAGE_JSON), |manifest| {
        if let Some(scripts) = manifest.object_value("scripts")
            && let Some(script) = text(&scripts, "lint")
        {
            match lint_script(&script, linter) {
                Some(script) => put(&scripts, "lint", &script, false),
                None => take(&scripts, "lint"),
            }
        }
        if let Some(development) = manifest.object_value("devDependencies") {
            for property in development.properties() {
                let name = key(&property);
                let eslint = eslint_dependency(&name) || name == eslint_config;
                let oxlint = OXLINT_TOOLS.contains(&name.as_str()) || name == oxlint_config;
                if eslint && !linter.eslint() || oxlint && !linter.oxlint() {
                    property.remove();
                }
            }
        }
    })
}

pub fn apply(
    root: &Path,
    linter: Linter,
    formatter: Formatter,
    manager: PackageManager,
) -> Result<(), Failed> {
    let packages = root.join(PACKAGES);
    let projects = projects(root);
    for project in &projects {
        without_linter(project, linter)?;
    }
    without_linter_configs(&packages, linter)?;
    let added: Vec<Tool> = if linter == Linter::Biome {
        vec![Tool::Biome]
    } else {
        match formatter {
            Formatter::Prettier => vec![Tool::Prettier],
            Formatter::Oxfmt => vec![Tool::Oxfmt],
            Formatter::None => Vec::new(),
        }
    };
    for tool in &added {
        added_package(root, *tool)?;
    }
    let shared = Shared::with(root, &added);
    for project in &projects {
        ignored_at_the_root(root, project)?;
        let mut linked = linked(&shared, false, Some(project), depth(root, project))?;
        linked.scripts.retain(|(name, _)| *name != "lint");
        linked_into(project, &linked, LINK, &[])?;
    }
    edit(&root.join(PACKAGE_JSON), |manifest| {
        let scripts = manifest.object_value_or_set("scripts");
        if linter == Linter::None {
            take(&scripts, "lint");
        }
        if !added.is_empty() && !projects.is_empty() {
            put(&scripts, "format", "axle run format", false);
        }
        if empty(&scripts) {
            take(manifest, "scripts");
        }
    })?;
    let link = link(manager, root);
    if link == LINK {
        return Ok(());
    }
    let manifests = projects
        .iter()
        .map(|folder| folder.join(PACKAGE_JSON))
        .chain(
            Tool::ALL
                .iter()
                .map(|tool| packages.join(tool.folder()).join(PACKAGE_JSON))
                .filter(|file| file.is_file()),
        );
    for file in manifests {
        relinked(&file, link)?;
    }
    Ok(())
}

fn without_linter_configs(packages: &Path, linter: Linter) -> Result<(), Failed> {
    if !linter.eslint() {
        remove(&packages.join(Tool::Eslint.folder()))?;
    }
    if linter.oxlint() {
        return Ok(());
    }
    remove(&packages.join(Tool::Oxlint.folder()))?;
    let eslint = packages.join(Tool::Eslint.folder());
    if !eslint.is_dir() {
        return Ok(());
    }
    write(&eslint.join("oxlint.mjs"), ESLINT_ONLY)?;
    let oxlint_config = format!("{SCOPE}/{}", Tool::Oxlint.folder());
    edit(&eslint.join(PACKAGE_JSON), |manifest| {
        if let Some(development) = manifest.object_value("devDependencies") {
            take(&development, OXLINT_IN_ESLINT);
            take(&development, OXLINT_TOOLS[0]);
            take(&development, &oxlint_config);
        }
    })
}

fn relinked(file: &Path, link: &str) -> Result<(), Failed> {
    edit(file, |manifest| {
        for section in ["dependencies", "devDependencies"] {
            let Some(listed) = manifest.object_value(section) else {
                continue;
            };
            for property in listed.properties() {
                if text(&listed, &key(&property)).as_deref() == Some(LINK) {
                    property.set_value(CstInputValue::String(link.to_owned()));
                }
            }
        }
    })
}
