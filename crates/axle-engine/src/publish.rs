use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use axle_config::{Config, Hosting};
use axle_plugin::Publishing;
use axle_release::Version;
use axle_repository::{PackageManager, Workspace};
use serde_json::{Value, json};
use ureq::Agent;

use crate::edits;
use crate::failed::Failed;
use crate::git::git;
use crate::npmrc::Npmrc;
use crate::plugins;
use crate::release::{self, Releasable};

const GITHUB_API: &str = "https://api.github.com";
const GITLAB_API: &str = "https://gitlab.com/api/v4";
const WAIT: Duration = Duration::from_secs(60);

type Chosen = (Releasable, String, String);

pub fn publish(
    workspace: &Workspace,
    config: &Config,
    dry_run: bool,
) -> Result<Vec<String>, Failed> {
    let root = workspace.root.as_path();
    let chosen = chosen(workspace, config)?;
    if chosen.is_empty() {
        return Ok(vec![
            "Nothing to publish: no package's version is tagged at this commit. Run axle release first."
                .to_owned(),
        ]);
    }
    let agent: Agent = Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(WAIT))
        .tls_config(axle_cache::tls())
        .user_agent(concat!("axle/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut lines = to_registry(&agent, workspace, &chosen, dry_run)?;
    lines.extend(through_plugins(root, config, &chosen, dry_run)?);
    if let Some(hosting) = config.release.hosting {
        lines.extend(hosted_releases(&agent, root, hosting, &chosen, dry_run)?);
    }
    Ok(lines)
}

fn chosen(workspace: &Workspace, config: &Config) -> Result<Vec<Chosen>, Failed> {
    let tags = release::released_at_head(&workspace.root)?;
    let releasable = release::releasable(workspace)?;
    let (schemes, member) = release::schemes(config, &releasable)?;
    let places: BTreeMap<String, (String, String)> = releasable
        .iter()
        .zip(&member)
        .filter_map(|(package, index)| {
            let scheme = schemes.get(*index)?;
            Some((
                package.name.clone(),
                (
                    scheme.tag(&package.name, &package.version),
                    scheme.changelog(package),
                ),
            ))
        })
        .collect();
    Ok(ordered(releasable)
        .into_iter()
        .filter_map(|package| {
            let (tag, notes) = places.get(&package.name)?.clone();
            tags.contains(&tag).then_some((package, tag, notes))
        })
        .collect())
}

fn to_registry(
    agent: &Agent,
    workspace: &Workspace,
    chosen: &[Chosen],
    dry_run: bool,
) -> Result<Vec<String>, Failed> {
    let root = workspace.root.as_path();
    let mut lines = Vec::new();
    for (package, _, _) in chosen {
        let shown = format!("{}@{}", package.name, package.version);
        let mut command: Vec<String> = publisher(workspace)
            .into_iter()
            .map(str::to_owned)
            .collect();
        if package.version.is_pre_release() {
            command.extend(["--tag".to_owned(), dist_tag(&package.version).to_owned()]);
        }
        if package.private {
            lines.push(format!("Skipped {shown}: it's private"));
        } else if published(agent, root, package)? {
            lines.push(format!("Skipped {shown}: the registry already has it"));
        } else if dry_run {
            lines.push(format!("Would publish {shown} with {}", command.join(" ")));
        } else {
            run(root, package, &command)?;
            lines.push(format!("Published {shown}"));
        }
    }
    Ok(lines)
}

fn through_plugins(
    root: &Path,
    config: &Config,
    chosen: &[Chosen],
    dry_run: bool,
) -> Result<Vec<String>, Failed> {
    let packages: Vec<Publishing> = chosen
        .iter()
        .map(|(package, _, _)| Publishing {
            name: package.name.clone(),
            version: package.version.to_string(),
            folder: package.folder.clone(),
            private: package.private,
        })
        .collect();
    let mut lines = Vec::new();
    for entry in &config.plugins {
        let plugin = plugins::plugin(root, entry)?;
        if let Some(answer) = axle_plugin::publish(&plugin, root, &packages, dry_run)? {
            lines.extend(
                answer
                    .published
                    .iter()
                    .map(|published| format!("Plugin {}: {published}", entry.name)),
            );
        }
    }
    Ok(lines)
}

fn hosted_releases(
    agent: &Agent,
    root: &Path,
    hosting: Hosting,
    chosen: &[Chosen],
    dry_run: bool,
) -> Result<Vec<String>, Failed> {
    let mut seen = BTreeSet::new();
    let mut lines = Vec::new();
    for (package, tag, file) in chosen {
        if !seen.insert(tag.clone()) {
            continue;
        }
        let notes = edits::read(root, file, "axle release publish")?
            .and_then(|text| axle_release::section(&text, &package.version))
            .unwrap_or_default();
        let release = Tagged {
            tag,
            notes: &notes,
            pre_release: package.version.is_pre_release(),
        };
        lines.push(hosted(agent, root, hosting, &release, dry_run)?);
    }
    Ok(lines)
}

fn ordered(packages: Vec<Releasable>) -> Vec<Releasable> {
    let names: BTreeSet<String> = packages
        .iter()
        .map(|package| package.name.clone())
        .collect();
    let mut waiting = packages;
    let mut done: BTreeSet<String> = BTreeSet::new();
    let mut ordered = Vec::new();
    while !waiting.is_empty() {
        let (ready, rest): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|package| {
            package
                .dependencies
                .iter()
                .all(|name| !names.contains(name) || done.contains(name) || *name == package.name)
        });
        if ready.is_empty() {
            ordered.extend(rest);
            break;
        }
        done.extend(ready.iter().map(|package| package.name.clone()));
        ordered.extend(ready);
        waiting = rest;
    }
    ordered
}

fn published(agent: &Agent, root: &Path, package: &Releasable) -> Result<bool, Failed> {
    let npmrc = Npmrc::read(root, &package.folder);
    let registry = npmrc.registry(&package.name, package.registry.as_deref());
    let url = format!("{registry}/{}", package.name.replacen('/', "%2f", 1));
    let mut request = agent
        .get(&url)
        .header("Accept", "application/vnd.npm.install-v1+json");
    if let Some(token) = npmrc.token(&registry) {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    let failed = |reason: String| {
        Failed::new(
            "publish-failed",
            &format!("couldn't ask {registry} about {}: {reason}", package.name),
            "Check the registry's address in publishConfig, .npmrc or npm_config_registry, and that it can be reached, then run axle release publish again.",
        )
    };
    let mut response = request.call().map_err(|error| failed(error.to_string()))?;
    match response.status().as_u16() {
        404 => Ok(false),
        200 => {
            let answer: Value = response
                .body_mut()
                .read_json()
                .map_err(|error| failed(error.to_string()))?;
            Ok(answer
                .get("versions")
                .and_then(Value::as_object)
                .is_some_and(|versions| {
                    versions.keys().any(|version| {
                        version
                            .parse::<Version>()
                            .is_ok_and(|version| version == package.version)
                    })
                }))
        }
        status => Err(failed(format!("it answered {status}"))),
    }
}

fn publisher(workspace: &Workspace) -> Vec<&'static str> {
    match workspace.package_manager {
        PackageManager::Pnpm => vec!["pnpm", "publish", "--no-git-checks"],
        PackageManager::Yarn
            if !fs::read_to_string(workspace.root.join("yarn.lock"))
                .is_ok_and(|lockfile| axle_lockfiles::yarn_classic(&lockfile)) =>
        {
            vec!["yarn", "npm", "publish"]
        }
        PackageManager::Bun => vec!["bun", "publish"],
        PackageManager::Aube => vec!["aube", "publish", "--no-git-checks"],
        PackageManager::Npm | PackageManager::Yarn | PackageManager::Nub => vec!["npm", "publish"],
    }
}

fn dist_tag(version: &Version) -> &str {
    version
        .identifier()
        .filter(|identifier| axle_release::identifier(identifier).is_ok())
        .unwrap_or("next")
}

fn run(root: &Path, package: &Releasable, command: &[String]) -> Result<(), Failed> {
    let Some((program, arguments)) = command.split_first() else {
        return Ok(());
    };
    let shown = format!("{}@{}", package.name, package.version);
    let failed = |reason: String| {
        Failed::new(
            "publish-failed",
            &format!("couldn't publish {shown}: {reason}"),
            "Fix what it printed, then run axle release publish again; the versions the registry already has are skipped.",
        )
    };
    let found = which::which(program).map_err(|error| failed(format!("{program}: {error}")))?;
    let status = Command::new(found)
        .args(arguments)
        .current_dir(root.join(&package.folder))
        .stdin(Stdio::null())
        .status()
        .map_err(|error| failed(error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(failed(format!(
            "{} exited with {status}",
            command.join(" ")
        )))
    }
}

struct Tagged<'a> {
    tag: &'a str,
    notes: &'a str,
    pre_release: bool,
}

struct Host {
    place: &'static str,
    api: String,
    token: Option<String>,
    header: &'static str,
    variable: &'static str,
}

impl Host {
    fn new(hosting: Hosting) -> Self {
        match hosting {
            Hosting::Github => Self {
                place: "GitHub",
                api: std::env::var("GITHUB_API_URL").unwrap_or_else(|_| GITHUB_API.to_owned()),
                token: std::env::var("GITHUB_TOKEN").ok(),
                header: "Authorization",
                variable: "GITHUB_TOKEN",
            },
            Hosting::Gitlab => {
                let (token, header) = match std::env::var("GITLAB_TOKEN") {
                    Ok(token) => (Some(token), "PRIVATE-TOKEN"),
                    Err(_) => (std::env::var("CI_JOB_TOKEN").ok(), "JOB-TOKEN"),
                };
                Self {
                    place: "GitLab",
                    api: std::env::var("CI_API_V4_URL").unwrap_or_else(|_| GITLAB_API.to_owned()),
                    token,
                    header,
                    variable: "GITLAB_TOKEN or CI_JOB_TOKEN",
                }
            }
        }
    }
}

fn hosted(
    agent: &Agent,
    root: &Path,
    hosting: Hosting,
    release: &Tagged<'_>,
    dry_run: bool,
) -> Result<String, Failed> {
    let Host {
        place,
        api,
        token,
        header,
        variable,
    } = Host::new(hosting);
    let tag = release.tag;
    if dry_run {
        return Ok(format!("Would create the {place} release {tag}"));
    }
    let Some(token) = token.filter(|token| !token.is_empty()) else {
        return Err(Failed::new(
            "hosting-token-missing",
            &format!("creating the {place} release {tag} needs {variable}"),
            format!(
                "Set {variable} to a token that can create releases, or take hosting out of [release] in axle.toml."
            ),
        ));
    };
    let repository = origin(root)?;
    let head = git(root, &["rev-parse", "HEAD"])?;
    let head = String::from_utf8_lossy(&head.stdout).trim().to_owned();
    let api = api.trim_end_matches('/');
    let (url, body, value) = match hosting {
        Hosting::Github => (
            format!("{api}/repos/{repository}/releases"),
            json!({ "tag_name": tag, "target_commitish": head, "name": tag, "body": release.notes, "prerelease": release.pre_release }),
            format!("Bearer {token}"),
        ),
        Hosting::Gitlab => (
            format!("{api}/projects/{}/releases", repository.replace('/', "%2F")),
            json!({ "tag_name": tag, "ref": head, "name": tag, "description": release.notes }),
            token,
        ),
    };
    let failed = |reason: String| {
        Failed::new(
            "publish-failed",
            &format!("couldn't create the {place} release {tag}: {reason}"),
            "Check the token and that the tag is pushed, then run axle release publish again.",
        )
    };
    let mut response = agent
        .post(&url)
        .header(header, &value)
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .map_err(|error| failed(error.to_string()))?;
    match response.status().as_u16() {
        200 | 201 => Ok(format!("Created the {place} release {tag}")),
        status @ (409 | 422) => {
            let answer = response.body_mut().read_to_string().unwrap_or_default();
            if status == 409 || answer.contains("already_exists") {
                Ok(format!(
                    "Skipped the {place} release {tag}: it's already there"
                ))
            } else {
                Err(failed(format!(
                    "{url} answered {status}: {}",
                    answer.trim()
                )))
            }
        }
        status => Err(failed(format!("{url} answered {status}"))),
    }
}

fn origin(root: &Path) -> Result<String, Failed> {
    let output = git(root, &["remote", "get-url", "origin"])?;
    let url = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let path = match url.split_once("://") {
        Some((_, rest)) => rest.split_once('/').map(|(_, path)| path),
        None => url.split_once(':').map(|(_, path)| path),
    };
    path.map(|path| path.trim_matches('/'))
        .map(|path| path.strip_suffix(".git").unwrap_or(path).to_owned())
        .filter(|path| output.status.success() && path.contains('/'))
        .ok_or_else(|| {
            Failed::new(
                "publish-failed",
                &"couldn't tell which repository origin points to",
                "Set origin to the repository's address, such as git remote add origin https://github.com/acme/shop.git.",
            )
        })
}
