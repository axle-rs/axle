use std::path::Path;

use serde_json::{Value, json};

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let output = axle_scm::run(root, args).ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && !text.is_empty()).then_some(text)
}

pub(crate) const REPOSITORY: &str = "AXLE_REPOSITORY";

fn named(address: &str) -> Option<String> {
    let address = address.trim_end_matches('/');
    let address = address.strip_suffix(".git").unwrap_or(address);
    let parts: Vec<&str> = address
        .split(['/', ':', '\\'])
        .filter(|part| !part.is_empty() && *part != "_git")
        .collect();
    match parts.as_slice() {
        [.., owner, name] => Some(format!("{owner}/{name}")),
        [name] => Some((*name).to_owned()),
        [] => None,
    }
}

fn web(address: &str) -> Option<String> {
    let address = address.trim_end_matches('/');
    let address = address.strip_suffix(".git").unwrap_or(address);
    let (host, path) = if let Some((_, rest)) = address.split_once("://") {
        let (authority, path) = rest.split_once('/')?;
        let host = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        if address.starts_with("http") {
            (host, path)
        } else {
            (host.split_once(':').map_or(host, |(host, _)| host), path)
        }
    } else {
        let (authority, path) = address.split_once(':')?;
        (authority.rsplit_once('@')?.1, path)
    };
    (!host.is_empty() && !path.is_empty()).then(|| format!("https://{host}/{path}"))
}

fn first(variable: &impl Fn(&str) -> Option<String>, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| variable(name))
}

fn branch(variable: &impl Fn(&str) -> Option<String>) -> Option<String> {
    first(
        variable,
        &[
            "GITHUB_HEAD_REF",
            "GITHUB_REF_NAME",
            "CI_MERGE_REQUEST_SOURCE_BRANCH_NAME",
            "CI_COMMIT_BRANCH",
            "BITBUCKET_BRANCH",
        ],
    )
    .or_else(|| {
        first(
            variable,
            &["SYSTEM_PULLREQUEST_SOURCEBRANCH", "BUILD_SOURCEBRANCH"],
        )?
        .strip_prefix("refs/heads/")
        .map(str::to_owned)
    })
}

fn pull_request(variable: &impl Fn(&str) -> Option<String>) -> Option<u64> {
    variable("GITHUB_REF")
        .and_then(|reference| {
            reference
                .strip_prefix("refs/pull/")?
                .split('/')
                .next()?
                .parse()
                .ok()
        })
        .or_else(|| {
            first(
                variable,
                &[
                    "CI_MERGE_REQUEST_IID",
                    "BITBUCKET_PR_ID",
                    "SYSTEM_PULLREQUEST_PULLREQUESTID",
                ],
            )?
            .parse()
            .ok()
        })
}

pub(crate) fn find(root: &Path, variable: impl Fn(&str) -> Option<String>, ci: bool) -> Value {
    let repository = first(
        &variable,
        &[
            REPOSITORY,
            "GITHUB_REPOSITORY",
            "CI_PROJECT_PATH",
            "BITBUCKET_REPO_FULL_NAME",
        ],
    )
    .or_else(|| named(&variable("BUILD_REPOSITORY_URI")?))
    .or_else(|| named(&git(root, &["remote", "get-url", "origin"])?))
    .or_else(|| Some(root.file_name()?.to_string_lossy().into_owned()));
    let url = variable("GITHUB_SERVER_URL")
        .zip(variable("GITHUB_REPOSITORY"))
        .map(|(server, repository)| format!("{server}/{repository}"))
        .or_else(|| first(&variable, &["CI_PROJECT_URL", "BITBUCKET_GIT_HTTP_ORIGIN"]))
        .or_else(|| web(&variable("BUILD_REPOSITORY_URI")?))
        .or_else(|| web(&git(root, &["remote", "get-url", "origin"])?));
    let branch = branch(&variable).or_else(|| git(root, &["symbolic-ref", "--short", "HEAD"]));
    let commit = first(
        &variable,
        &[
            "GITHUB_SHA",
            "CI_COMMIT_SHA",
            "BITBUCKET_COMMIT",
            "BUILD_SOURCEVERSION",
        ],
    )
    .or_else(|| git(root, &["rev-parse", "HEAD"]));
    let last = |format: &str| git(root, &["log", "-1", "--no-merges", format]);
    json!({
        "repository": repository,
        "url": url,
        "branch": branch,
        "commit": commit,
        "message": last("--format=%s"),
        "author": last("--format=%an"),
        "pullRequest": pull_request(&variable),
        "ci": ci,
    })
}
