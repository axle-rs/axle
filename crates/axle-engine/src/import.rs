use std::path::Path;

use axle_repository::Workspace;

use crate::failed::Failed;
use crate::git::git;

const FETCHED: &str = "FETCH_HEAD";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub folder: String,
    pub in_workspace: bool,
    pub install: String,
}

pub fn import(
    workspace: &Workspace,
    repository: &str,
    folder: &str,
    branch: Option<&str>,
) -> Result<Imported, Failed> {
    let root = workspace.root.as_path();
    let folder = checked(repository, folder, branch)?;
    if root.join(&folder).symlink_metadata().is_ok() {
        return Err(Failed::new(
            "import-folder-exists",
            &format!("{folder} is already there"),
            "axle import brings a repository into a new folder. Choose another, or move this one first.",
        ));
    }
    check_clean(root)?;
    finish_import(root, repository, &folder, branch)?;
    let in_workspace = axle_repository::discover(root).is_ok_and(|found| {
        found.packages.iter().any(|package| {
            let path = package.path.to_string();
            path == folder || path.starts_with(&format!("{folder}/"))
        })
    });
    Ok(Imported {
        folder,
        in_workspace,
        install: format!("{} install", workspace.package_manager.program()),
    })
}

fn checked(repository: &str, folder: &str, branch: Option<&str>) -> Result<String, Failed> {
    if repository.starts_with('-')
        || branch.is_some_and(|branch| {
            branch.starts_with(['-', '+']) || branch.contains([':', '*']) || branch.is_empty()
        })
    {
        return Err(Failed::new(
            "import-failed",
            &format!("{repository} isn't a repository Axle can import"),
            "Give the repository's address or folder, not starting with -, and a branch's name, with no :, * or leading - or +.",
        ));
    }
    axle_generate::inside("", folder).ok_or_else(|| {
        Failed::new(
            "import-failed",
            &format!("{folder} isn't a folder inside the repository"),
            "Give a folder relative to the repository's root, such as packages/billing.",
        )
    })
}

fn check_clean(root: &Path) -> Result<(), Failed> {
    let status = git(root, &["status", "--porcelain"])?;
    if !status.status.success() {
        return Err(Failed::new(
            "not-a-git-repository",
            &"axle import needs a Git repository to import into",
            "Run git init in the repository's root first.",
        ));
    }
    if !status.stdout.is_empty() {
        return Err(Failed::new(
            "import-needs-a-clean-tree",
            &"the repository has changes that aren't committed",
            "Commit or stash them, so the import is a commit of its own, then run axle import again.",
        ));
    }
    Ok(())
}

fn finish_import(
    root: &Path,
    repository: &str,
    folder: &str,
    branch: Option<&str>,
) -> Result<(), Failed> {
    let prefix = git(root, &["rev-parse", "--show-prefix"])?;
    let prefix = String::from_utf8_lossy(&prefix.stdout).trim().to_owned();
    let local = Path::new(repository);
    let fetched = if local.is_relative() && local.exists() {
        std::path::absolute(local)
            .map_or_else(|_| repository.to_owned(), |path| path.display().to_string())
    } else {
        repository.to_owned()
    };
    let mut fetch = vec!["fetch", "--no-tags", "--end-of-options", fetched.as_str()];
    fetch.push(branch.unwrap_or("HEAD"));
    succeeded(root, &fetch, "fetch")?;
    succeeded(
        root,
        &[
            "merge",
            "--strategy=ours",
            "--no-commit",
            "--allow-unrelated-histories",
            FETCHED,
        ],
        "merge",
    )?;
    let prefix = format!("--prefix={prefix}{folder}/");
    let message = format!("Import {} into {folder}", shown(repository));
    let finished = succeeded(root, &["read-tree", &prefix, "-u", FETCHED], "read-tree")
        .and_then(|()| succeeded(root, &["commit", "--quiet", "-m", &message], "commit"));
    if finished.is_err() {
        let _ = git(root, &["merge", "--abort"]);
    }
    finished
}

#[must_use]
pub fn shown(repository: &str) -> String {
    let Some((scheme, rest)) = repository.split_once("://") else {
        return repository.to_owned();
    };
    let host_end = rest.find('/').unwrap_or(rest.len());
    match rest[..host_end].rfind('@') {
        Some(at) => format!("{scheme}://{}", &rest[at + 1..]),
        None => repository.to_owned(),
    }
}

fn succeeded(root: &Path, arguments: &[&str], step: &str) -> Result<(), Failed> {
    let output = git(root, arguments)?;
    if output.status.success() {
        return Ok(());
    }
    Err(Failed::new(
        "import-failed",
        &format!(
            "git {step} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ),
        "Nothing was imported. Check the repository's address and branch, and that you can reach it.",
    ))
}
