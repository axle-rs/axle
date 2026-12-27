use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use axle_repository::PackageManager;
use flate2::read::GzDecoder;
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstRootNode};
use serde::Deserialize;

use crate::edits::{self, MANIFEST, PNPM_WORKSPACE};
use crate::failed::Failed;
use crate::generate;
use crate::http;
use crate::repository::{self, Plugins};
use crate::tooling::{self, Formatter, Linter};

const TEMPLATES_VARIABLE: &str = "AXLE_TEMPLATES";
const REPOSITORY: &str = "axle-rs/axle-templates";
const UNREACHABLE_HINT: &str = "Check your connection. If you have access to the repository, sign in with gh auth login or set GITHUB_TOKEN.";
const INDEX: &str = "templates.json";
const YARN_IGNORED: &str =
    ".yarn/*\n!.yarn/patches\n!.yarn/plugins\n!.yarn/releases\n!.yarn/sdks\n!.yarn/versions\n";
const README: &str = "README.md";
const ROOT_SUFFIX: &str = "-monorepo";
const LIMIT: u64 = 64 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(60);
const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MANAGERS: [PackageManager; 6] = [
    PackageManager::Pnpm,
    PackageManager::Npm,
    PackageManager::Yarn,
    PackageManager::Bun,
    PackageManager::Nub,
    PackageManager::Aube,
];
pub const PROVIDERS: [(&str, &str); 3] = [
    ("github", "GitHub Actions"),
    ("gitlab", "GitLab CI"),
    ("bitbucket", "Bitbucket Pipelines"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Empty,
    FullStack,
    Frontend,
    Backend,
    Mobile,
    Library,
}

impl Kind {
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::FullStack => "Full-stack",
            Self::Frontend => "Frontend",
            Self::Backend => "Backend",
            Self::Mobile => "Mobile",
            Self::Library => "Library",
            Self::Empty => "Empty",
        }
    }

    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::FullStack => "a web app and an API side by side",
            Self::Frontend => "a web app",
            Self::Backend => "an API server",
            Self::Mobile => "an iOS and Android app",
            Self::Library => "a package to publish to npm",
            Self::Empty => "just the workspace, to add your own",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Template {
    pub name: String,
    pub title: String,
    pub kind: Kind,
    pub description: String,
    #[serde(default)]
    pub plugins: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Index {
    templates: Vec<Template>,
}

#[derive(Debug)]
enum Source {
    Folder(PathBuf),
    Archive(Vec<u8>),
}

#[derive(Debug)]
pub struct Templates {
    source: Source,
    pub listed: Vec<Template>,
}

impl Templates {
    #[must_use]
    pub fn kinds(&self) -> Vec<Kind> {
        let mut kinds: Vec<Kind> = self.listed.iter().map(|template| template.kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    }

    #[must_use]
    pub fn of(&self, kind: Kind) -> Vec<&Template> {
        self.listed
            .iter()
            .filter(|template| template.kind == kind)
            .collect()
    }

    pub fn find(&self, name: &str) -> Result<&Template, Failed> {
        self.listed
            .iter()
            .find(|template| template.name == name)
            .ok_or_else(|| {
                let names: Vec<&str> = self
                    .listed
                    .iter()
                    .map(|template| template.name.as_str())
                    .collect();
                Failed::new(
                    "unknown-template",
                    &format!("there's no template named {name}"),
                    format!("Choose one of {}.", names.join(", ")),
                )
            })
    }
}

fn unreachable(reason: &str) -> Failed {
    unreachable_from(REPOSITORY, reason)
}

fn unreachable_from(repository: &str, reason: &str) -> Failed {
    if repository == REPOSITORY {
        Failed::new(
            "templates-unreachable",
            &format!("couldn't download the templates from github.com/{repository}: {reason}"),
            UNREACHABLE_HINT,
        )
    } else {
        Failed::new(
            "repository-unreachable",
            &format!("couldn't download the files from github.com/{repository}: {reason}"),
            UNREACHABLE_HINT,
        )
    }
}

fn token() -> Option<String> {
    ["GH_TOKEN", "GITHUB_TOKEN"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|token| !token.is_empty()))
        .or_else(|| {
            let gh = which::which("gh").ok()?;
            let output = Command::new(gh)
                .args(["auth", "token"])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()?;
            let token = String::from_utf8(output.stdout).ok()?.trim().to_owned();
            (output.status.success() && !token.is_empty()).then_some(token)
        })
}

fn download() -> Result<Vec<u8>, Failed> {
    tarball(REPOSITORY, &[format!("v{VERSION}"), "main".to_owned()])
}

fn tarball(repository: &str, references: &[String]) -> Result<Vec<u8>, Failed> {
    let unreachable = |reason: &str| unreachable_from(repository, reason);
    let agent = http::agent(WAIT);
    let api = http::github_api();
    let token = token();
    for reference in references {
        let url = format!(
            "{}/repos/{repository}/tarball/{reference}",
            api.trim_end_matches('/')
        );
        let mut request = agent
            .get(&url)
            .header("Accept", "application/vnd.github+json");
        if let Some(token) = &token {
            request = request.header("Authorization", &format!("Bearer {token}"));
        }
        let mut response = request
            .call()
            .map_err(|error| unreachable(&error.to_string()))?;
        match response.status().as_u16() {
            200 => {
                return response
                    .body_mut()
                    .with_config()
                    .limit(LIMIT)
                    .read_to_vec()
                    .map_err(|error| unreachable(&error.to_string()));
            }
            404 => {}
            status => return Err(unreachable(&format!("GitHub answered {status}"))),
        }
    }
    Err(unreachable(if token.is_some() {
        "the repository wasn't found with your GitHub sign-in"
    } else {
        "the repository wasn't found"
    }))
}

fn inside(path: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    parts.next()?;
    let rest: PathBuf = parts.collect();
    rest.components()
        .all(|part| matches!(part, Component::Normal(_)))
        .then_some(rest)
}

pub fn download_folder(
    repository: &str,
    reference: Option<&str>,
    path: &str,
    target: &Path,
    skipped: &[&str],
) -> Result<(), Failed> {
    let references = [reference.unwrap_or("HEAD").to_owned()];
    extract(&tarball(repository, &references)?, path, target, skipped)
}

pub fn download_template(path: &str, target: &Path, skipped: &[&str]) -> Result<(), Failed> {
    match std::env::var_os(TEMPLATES_VARIABLE).filter(|folder| !folder.is_empty()) {
        Some(folder) => edits::copy_folder(
            &PathBuf::from(folder).join(path),
            target,
            skipped,
            "axle generate",
        ),
        None => extract(&download()?, path, target, skipped),
    }
}

fn extract(bytes: &[u8], path: &str, target: &Path, skipped: &[&str]) -> Result<(), Failed> {
    let prefix = Path::new(path);
    each_file(bytes, |file, contents| {
        let Ok(rest) = file.strip_prefix(prefix) else {
            return Ok(());
        };
        if rest
            .components()
            .any(|part| skipped.contains(&part.as_os_str().to_string_lossy().as_ref()))
        {
            return Ok(());
        }
        let destination = target.join(rest);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| not_written(parent, &error))?;
        }
        let mut written =
            fs::File::create(&destination).map_err(|error| not_written(&destination, &error))?;
        std::io::copy(contents, &mut written).map_err(|error| not_written(&destination, &error))?;
        Ok(())
    })
}

fn each_file(
    bytes: &[u8],
    mut each: impl FnMut(&Path, &mut dyn Read) -> Result<(), Failed>,
) -> Result<(), Failed> {
    let damaged = |error: std::io::Error| unreachable(&format!("the download is damaged: {error}"));
    let mut archive = tar::Archive::new(GzDecoder::new(bytes));
    for entry in archive.entries().map_err(damaged)? {
        let mut entry = entry.map_err(damaged)?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path().map_err(damaged)?.into_owned();
        if let Some(path) = inside(&path) {
            each(&path, &mut entry)?;
        }
    }
    Ok(())
}

fn parsed(text: &str) -> Result<Vec<Template>, Failed> {
    serde_json::from_str::<Index>(text)
        .map(|index| index.templates)
        .map_err(|error| unreachable(&format!("{INDEX} has a mistake: {error}")))
}

pub fn templates() -> Result<Templates, Failed> {
    if let Some(folder) = std::env::var_os(TEMPLATES_VARIABLE).filter(|folder| !folder.is_empty()) {
        let folder = PathBuf::from(folder);
        let text = fs::read_to_string(folder.join(INDEX))
            .map_err(|error| edits::unreadable(INDEX, &error, "axle create"))?;
        return Ok(Templates {
            listed: parsed(&text)?,
            source: Source::Folder(folder),
        });
    }
    let bytes = download()?;
    let mut index = None;
    each_file(&bytes, |path, file| {
        if path == Path::new(INDEX) {
            let mut text = String::new();
            file.read_to_string(&mut text)
                .map_err(|error| unreachable(&error.to_string()))?;
            index = Some(text);
        }
        Ok(())
    })?;
    let index = index.ok_or_else(|| unreachable(&format!("it has no {INDEX}")))?;
    Ok(Templates {
        listed: parsed(&index)?,
        source: Source::Archive(bytes),
    })
}

fn not_written(file: &Path, error: &std::io::Error) -> Failed {
    edits::not_written_by(file, error, "axle create")
}

fn copy_folder(from: &Path, to: &Path) -> Result<(), Failed> {
    edits::copy_folder(from, to, &[], "axle create")
}

fn copy(templates: &Templates, template: &Template, target: &Path) -> Result<(), Failed> {
    match &templates.source {
        Source::Folder(folder) => copy_folder(&folder.join(&template.name), target),
        Source::Archive(bytes) => each_file(bytes, |path, file| {
            let Ok(rest) = path.strip_prefix(&template.name) else {
                return Ok(());
            };
            let destination = target.join(rest);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|error| not_written(parent, &error))?;
            }
            let mut written = fs::File::create(&destination)
                .map_err(|error| not_written(&destination, &error))?;
            std::io::copy(file, &mut written).map_err(|error| not_written(&destination, &error))?;
            Ok(())
        }),
    }
}

fn check_name(name: &str) -> Result<(), String> {
    let allowed = |character: char| {
        character.is_ascii_lowercase() || character.is_ascii_digit() || "._-".contains(character)
    };
    match name.chars().next() {
        None => Err("give it a name".to_owned()),
        Some(first) if !first.is_ascii_lowercase() && !first.is_ascii_digit() => {
            Err("start it with a lowercase letter or a digit".to_owned())
        }
        _ if !name.chars().all(allowed) => {
            Err("use only lowercase letters, digits, '.', '_' and '-'".to_owned())
        }
        _ => Ok(()),
    }
}

pub fn check_folder(folder: &Path) -> Result<(), String> {
    if folder.is_file() {
        return Err("it's a file: choose an empty or new folder".to_owned());
    }
    if fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err("it already has files in it: choose an empty or new folder".to_owned());
    }
    let name = folder
        .file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned());
    check_name(&name).map_err(|reason| format!("{name} can't be a package name: {reason}"))
}

#[must_use]
pub const fn run_command(manager: PackageManager) -> &'static str {
    match manager {
        PackageManager::Pnpm => "pnpm",
        PackageManager::Yarn => "yarn",
        PackageManager::Npm => "npm run",
        PackageManager::Bun => "bun run",
        PackageManager::Nub => "nub run",
        PackageManager::Aube => "aube run",
    }
}

#[must_use]
pub const fn axle_command(manager: PackageManager) -> &'static str {
    match manager {
        PackageManager::Pnpm => "pnpm exec axle",
        PackageManager::Npm => "npx --no axle",
        PackageManager::Yarn => "yarn axle",
        PackageManager::Bun => "bunx axle",
        PackageManager::Nub => "nubx axle",
        PackageManager::Aube => "aube exec axle",
    }
}

#[must_use]
pub fn installed(manager: PackageManager) -> bool {
    which::which(manager.program()).is_ok()
}

fn agent_version(manager: PackageManager, user_agent: Option<&str>) -> Option<String> {
    let first = user_agent?.split(' ').next()?;
    let (name, version) = first.split_once('/')?;
    (name == manager.program()).then(|| version.to_owned())
}

fn version_shape(version: &str) -> bool {
    let mut parts = version.splitn(3, '.');
    parts
        .next()
        .is_some_and(|major| major.parse::<u64>().is_ok())
        && parts
            .next()
            .is_some_and(|minor| minor.parse::<u64>().is_ok())
        && parts.next().is_some_and(|patch| {
            patch
                .split(['-', '+'])
                .next()
                .is_some_and(|patch| patch.parse::<u64>().is_ok())
        })
}

#[must_use]
pub fn manager_version(manager: PackageManager, user_agent: Option<&str>) -> Option<String> {
    agent_version(manager, user_agent)
        .or_else(|| {
            let program = which::which(manager.program()).ok()?;
            let output = Command::new(program)
                .arg("--version")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()?;
            String::from_utf8(output.stdout).ok()
        })
        .map(|version| version.trim().trim_start_matches('v').to_owned())
        .filter(|version| version_shape(version))
}

#[must_use]
pub fn default_manager(user_agent: Option<&str>) -> PackageManager {
    let named = user_agent
        .and_then(|agent| agent.split(['/', ' ']).next())
        .and_then(|name| {
            MANAGERS
                .into_iter()
                .find(|manager| manager.program() == name)
        });
    named.unwrap_or_else(|| {
        if installed(PackageManager::Pnpm) {
            PackageManager::Pnpm
        } else {
            PackageManager::Npm
        }
    })
}

fn invalid(file: &Path, reason: &str) -> Failed {
    Failed::new(
        "file-has-a-mistake",
        &format!("{} in the template has a mistake: {reason}", file.display()),
        "Report it at github.com/axle-rs/axle/issues, naming the template.",
    )
}

#[derive(Debug, Deserialize)]
struct PnpmWorkspace {
    #[serde(default)]
    packages: Vec<String>,
}

fn folders(target: &Path) -> Result<Vec<String>, Failed> {
    let file = target.join(PNPM_WORKSPACE);
    match fs::read_to_string(&file) {
        Ok(text) => serde_saphyr::from_str::<PnpmWorkspace>(&text)
            .map(|workspace| workspace.packages)
            .map_err(|error| invalid(&file, &error.to_string())),
        Err(_) => Ok(Vec::new()),
    }
}

fn depended_on(target: &Path, folders: &[String], name: &str) -> bool {
    folders
        .iter()
        .map(|pattern| pattern.trim_end_matches("/*"))
        .filter_map(|group| fs::read_dir(target.join(group)).ok())
        .flat_map(Iterator::flatten)
        .filter_map(|entry| fs::read_to_string(entry.path().join(MANIFEST)).ok())
        .filter_map(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .any(|manifest| {
            ["dependencies", "devDependencies"]
                .iter()
                .any(|kind| manifest[kind].get(name).is_some())
        })
}

fn manifest(
    target: &Path,
    name: &str,
    manager: PackageManager,
    version: Option<&str>,
    folders: &[String],
) -> Result<(), Failed> {
    let file = target.join(MANIFEST);
    let text = fs::read_to_string(&file)
        .map_err(|error| edits::unreadable(MANIFEST, &error, "axle create"))?;
    let root = CstRootNode::parse(&text, &ParseOptions::default())
        .map_err(|error| invalid(&file, &error.to_string()))?;
    let object = root
        .object_value()
        .ok_or_else(|| invalid(&file, "it isn't a JSON object"))?;
    match object.get("name") {
        Some(property) => property.set_value(CstInputValue::String(name.to_owned())),
        None => {
            object.insert(0, "name", CstInputValue::String(name.to_owned()));
        }
    }
    if manager != PackageManager::Pnpm && !folders.is_empty() {
        let after = object
            .properties()
            .iter()
            .position(|property| {
                property
                    .name()
                    .and_then(|name| name.decoded_value().ok())
                    .as_deref()
                    == Some("private")
            })
            .map_or(1, |index| index + 1);
        object.insert(
            after,
            "workspaces",
            CstInputValue::Array(
                folders
                    .iter()
                    .map(|folder| CstInputValue::String(folder.clone()))
                    .collect(),
            ),
        );
    }
    object.object_value_or_set("devDependencies").append(
        "@axle-rs/axle",
        CstInputValue::String(format!("^{VERSION}")),
    );
    if let Some(version) = version {
        let field = format!("{}@{version}", manager.program());
        match object.get("packageManager") {
            Some(property) => property.set_value(CstInputValue::String(field)),
            None => {
                object.append("packageManager", CstInputValue::String(field));
            }
        }
    }
    fs::write(&file, root.to_string()).map_err(|error| not_written(&file, &error))
}

#[derive(Debug, Clone, Copy)]
pub struct Choices<'a> {
    pub manager: PackageManager,
    pub version: Option<&'a str>,
    pub linter: Linter,
    pub formatter: Formatter,
}

pub fn write(
    templates: &Templates,
    template: &Template,
    target: &Path,
    choices: Choices<'_>,
) -> Result<(), Failed> {
    let Choices {
        manager, version, ..
    } = choices;
    check_folder(target).map_err(|reason| {
        Failed::new(
            "create-folder-not-empty",
            &format!(
                "can't create the monorepo in {}: {reason}",
                target.display()
            ),
            "Give axle create a new or empty folder.",
        )
    })?;
    copy(templates, template, target)?;
    let config = target.join(edits::CONFIG);
    if !config.exists() {
        fs::write(&config, crate::init::SCHEMA).map_err(|error| not_written(&config, &error))?;
    }
    let name = target
        .file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned());
    let folders = folders(target)?;
    let root = if depended_on(target, &folders, &name) {
        format!("{name}{ROOT_SUFFIX}")
    } else {
        name.clone()
    };
    manifest(target, &root, manager, version, &folders)?;
    let file = target.join(PNPM_WORKSPACE);
    if manager == PackageManager::Pnpm {
        let mut text = fs::read_to_string(&file).unwrap_or_default();
        if !text.contains("minimumReleaseAgeExclude") {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str("minimumReleaseAgeExclude:\n    - '@axle-rs/*'\n");
            fs::write(&file, text).map_err(|error| not_written(&file, &error))?;
        }
    } else if file.is_file() {
        fs::remove_file(&file).map_err(|error| not_written(&file, &error))?;
    }
    if manager == PackageManager::Yarn && version.is_none_or(|version| !version.starts_with("1.")) {
        let file = target.join(".yarnrc.yml");
        fs::write(
            &file,
            "nodeLinker: node-modules\nnpmPreapprovedPackages:\n  - '@axle-rs/*'\n",
        )
        .map_err(|error| not_written(&file, &error))?;
        let ignore = target.join(".gitignore");
        let mut text = fs::read_to_string(&ignore).unwrap_or_default();
        if !text.contains(".yarn/") {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(YARN_IGNORED);
            fs::write(&ignore, text).map_err(|error| not_written(&ignore, &error))?;
        }
    }
    tooling::apply(target, choices.linter, choices.formatter, manager)?;
    let readme = target.join(README);
    if let Ok(text) = fs::read_to_string(&readme) {
        let text = commands(&text, &root_scripts(target));
        let filled = [
            ("{{name}}", name.as_str()),
            ("{{run}}", run_command(manager)),
            ("{{axle}}", axle_command(manager)),
            ("{{manager}}", manager.program()),
        ]
        .iter()
        .fold(text, |text, (placeholder, value)| {
            text.replace(placeholder, value)
        });
        fs::write(&readme, filled).map_err(|error| not_written(&readme, &error))?;
    }
    Ok(())
}

fn root_scripts(target: &Path) -> Vec<String> {
    fs::read_to_string(target.join(MANIFEST))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|manifest| {
            manifest["scripts"]
                .as_object()
                .map(|scripts| scripts.keys().cloned().collect())
        })
        .unwrap_or_default()
}

fn commands(text: &str, scripts: &[String]) -> String {
    const RUN: &str = "{{run}} ";
    let all: Vec<&str> = text.lines().collect();
    let listed: Vec<&str> = all
        .iter()
        .filter_map(|line| line.strip_prefix(RUN))
        .collect();
    let missing: Vec<&String> = scripts
        .iter()
        .filter(|script| !listed.contains(&script.as_str()))
        .collect();
    let last = all.iter().rposition(|line| line.starts_with(RUN));
    let mut lines: Vec<String> = Vec::new();
    for (number, line) in all.iter().enumerate() {
        let kept = line
            .strip_prefix(RUN)
            .is_none_or(|script| scripts.iter().any(|known| known == script));
        if kept {
            lines.push((*line).to_owned());
        }
        if Some(number) == last {
            lines.extend(missing.iter().map(|script| format!("{RUN}{script}")));
        }
    }
    let mut joined = lines.join("\n");
    if text.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

pub fn ci(target: &Path, provider: &str) -> Result<Vec<String>, Failed> {
    let mut workspace = axle_repository::discover(target).map_err(Failed::from)?;
    let config = repository::configure(&mut workspace, Plugins::Optional)?;
    let chosen = generate::find(&workspace, &config, crate::ci::CI)?;
    let values = BTreeMap::from([
        ("provider".to_owned(), provider.to_owned()),
        ("tasks".to_owned(), crate::ci::usual_tasks(&workspace)),
        ("jobs".to_owned(), "1".to_owned()),
    ]);
    let planned = generate::plan(&workspace, &config, &chosen, &values, None)?;
    edits::write(target, &planned.changes)?;
    Ok(planned
        .changes
        .iter()
        .map(|change| change.file.clone())
        .collect())
}

pub fn git(target: &Path) -> Result<bool, Failed> {
    let run = |arguments: &[&str]| axle_scm::run(target, arguments).map_err(Failed::from);
    let chosen = run(&["config", "--get", "init.defaultBranch"])?;
    let initialised = if chosen.status.success() {
        run(&["init", "--quiet"])?
    } else {
        run(&["init", "--quiet", "--initial-branch=main"])?
    };
    if !initialised.status.success() {
        return Err(Failed::new(
            "git-failed",
            &format!(
                "git init didn't work: {}",
                String::from_utf8_lossy(&initialised.stderr).trim()
            ),
            "Run git init in the new folder yourself.",
        ));
    }
    let added = run(&["add", "--all"])?;
    let committed = added.status.success()
        && run(&[
            "commit",
            "--quiet",
            "--message",
            "Initial commit from axle create",
        ])?
        .status
        .success();
    Ok(committed)
}
