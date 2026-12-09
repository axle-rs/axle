use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;

use axle_config::Config;
use axle_generate::Variable;
use axle_repository::{PackageManager, Workspace};

use crate::installs_axle;

pub(crate) const CI: &str = "ci";
pub(crate) const DESCRIPTION: &str = "A CI workflow that runs what each change affects";
const PROVIDER: &str = "provider";
const TASKS: &str = "tasks";
const JOBS: &str = "jobs";
const PROVIDERS: [&str; 3] = ["github", "gitlab", "bitbucket"];
const USUAL_TASKS: [&str; 3] = ["build", "test", "lint"];
const TASK_LIST: &str = "[A-Za-z0-9_.:#@/-]+( [A-Za-z0-9_.:#@/-]+)*";
const AFFECTED: &str = " --affected";

pub(crate) fn usual_tasks(workspace: &Workspace) -> String {
    let usual: Vec<&str> = USUAL_TASKS
        .into_iter()
        .filter(|task| {
            workspace
                .packages
                .iter()
                .any(|package| package.scripts.iter().any(|script| script == task))
        })
        .collect();
    if usual.is_empty() {
        USUAL_TASKS[0].to_owned()
    } else {
        usual.join(" ")
    }
}

pub(crate) fn variables(workspace: &Workspace) -> Vec<Variable> {
    let tasks = usual_tasks(workspace);
    let mut provider = Variable::listed(
        PROVIDER,
        "Which CI service",
        PROVIDERS
            .iter()
            .map(|&provider| provider.to_owned())
            .collect(),
    )
    .defaulting(PROVIDERS[0].to_owned());
    provider.titles = [
        ("github", "GitHub"),
        ("gitlab", "GitLab"),
        ("bitbucket", "Bitbucket"),
    ]
    .into_iter()
    .map(|(value, title)| (value.to_owned(), title.to_owned()))
    .collect();
    vec![
        provider,
        Variable::new(TASKS, "The tasks to run, separated by spaces", TASK_LIST)
            .defaulting(tasks)
            .helped("Each change runs only the ones it affects."),
        Variable::new(
            JOBS,
            "How many parallel jobs share the tasks, each running its shard",
            "[1-9][0-9]?",
        )
        .defaulting("1".to_owned())
        .helped("More jobs finish sooner on a large repository."),
    ]
}

pub(crate) fn files(
    workspace: &Workspace,
    config: &Config,
    values: &BTreeMap<String, String>,
) -> (Vec<(String, String)>, Vec<String>) {
    let value = |name: &str| values.get(name).map_or("", String::as_str);
    let tools = Tools::of(workspace);
    let run = format!("{} run {}{AFFECTED}", tools.axle, value(TASKS));
    let jobs = value(JOBS).parse().unwrap_or(1);
    let secrets = secrets(config);
    let (file, text, place) = match value(PROVIDER) {
        "gitlab" => (
            ".gitlab-ci.yml",
            gitlab(&tools, &run, jobs),
            "the project's CI/CD variables",
        ),
        "bitbucket" => (
            "bitbucket-pipelines.yml",
            bitbucket(&tools, &run, jobs),
            "the repository's variables in Bitbucket",
        ),
        _ => (
            ".github/workflows/axle.yml",
            github(&tools, &run, &secrets, jobs),
            "the repository's secrets in GitHub",
        ),
    };
    let mut next = Vec::new();
    if !secrets.is_empty() {
        next.push(format!(
            "Add {} to {place}, so CI can use the remote cache.",
            listed(&secrets)
        ));
    }
    next.push(format!("Commit {file} to start using it."));
    (vec![(file.to_owned(), text)], next)
}

pub(crate) fn command(workspace: &Workspace) -> &'static str {
    if installs_axle(workspace) {
        crate::create::axle_command(workspace.package_manager)
    } else {
        "axle"
    }
}

const NUB: &str = "npm install --global @nubjs/nub";
const AUBE: &str = "npm install --global --ignore-scripts=false @endevco/aube";

struct Tools {
    manager: PackageManager,
    yarn_one: bool,
    install: &'static str,
    axle: &'static str,
    global: bool,
}

impl Tools {
    fn of(workspace: &Workspace) -> Self {
        let manager = workspace.package_manager;
        let yarn_one = manager == PackageManager::Yarn
            && fs::read_to_string(workspace.root.join("yarn.lock"))
                .is_ok_and(|lockfile| axle_lockfiles::yarn_classic(&lockfile));
        let install = match manager {
            PackageManager::Pnpm => "pnpm install --frozen-lockfile",
            PackageManager::Npm => "npm ci",
            PackageManager::Yarn if yarn_one => "yarn install --frozen-lockfile",
            PackageManager::Yarn => "yarn install --immutable",
            PackageManager::Bun => "bun install --frozen-lockfile",
            PackageManager::Nub => "nub ci",
            PackageManager::Aube => "aube ci",
        };
        Self {
            manager,
            yarn_one,
            install,
            axle: command(workspace),
            global: !installs_axle(workspace),
        }
    }

    fn setup(&self) -> Option<&'static str> {
        match self.manager {
            PackageManager::Pnpm => Some("npm install --global corepack && corepack enable"),
            PackageManager::Yarn if !self.yarn_one => {
                Some("npm install --global corepack && corepack enable")
            }
            PackageManager::Bun => Some("npm install --global bun"),
            PackageManager::Nub => Some(NUB),
            PackageManager::Aube => Some(AUBE),
            PackageManager::Npm | PackageManager::Yarn => None,
        }
    }

    fn commands(&self) -> Vec<&'static str> {
        let mut commands: Vec<&'static str> = self.setup().into_iter().collect();
        commands.push(self.install);
        if self.global {
            commands.push("npm install --global @axle-rs/axle");
        }
        commands
    }
}

fn secrets(config: &Config) -> Vec<&'static str> {
    let remote = &config.cache.remote;
    let mut secrets = match remote.url.as_ref().map(|url| url.value.as_str()) {
        Some(url) if url.starts_with("s3://") => vec!["AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY"],
        Some(url) if url.starts_with("azure://") => vec!["AZURE_STORAGE_KEY"],
        Some(url) if url.starts_with("http://") || url.starts_with("https://") => {
            vec!["AXLE_REMOTE_CACHE_TOKEN"]
        }
        _ => Vec::new(),
    };
    if remote.signature.as_ref().is_some_and(|on| on.value) {
        secrets.push("AXLE_REMOTE_CACHE_SIGNATURE_KEY");
    }
    if remote.encryption.as_ref().is_some_and(|on| on.value) {
        secrets.push("AXLE_REMOTE_CACHE_ENCRYPTION_KEY");
    }
    secrets
}

fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn github(tools: &Tools, run: &str, secrets: &[&str], jobs: usize) -> String {
    let mut text = String::from(
        "name: CI\n\non:\n  push:\n    branches: [main]\n  pull_request:\n\njobs:\n  axle:\n    runs-on: ubuntu-latest\n",
    );
    let shard = if jobs > 1 {
        let shards: Vec<String> = (1..=jobs).map(|shard| shard.to_string()).collect();
        let _ = write!(
            text,
            "    strategy:\n      fail-fast: false\n      matrix:\n        shard: [{}]\n",
            shards.join(", ")
        );
        "${{ matrix.shard }}-"
    } else {
        ""
    };
    text.push_str(
        "    steps:\n      - uses: actions/checkout@v7\n        with:\n          fetch-depth: 0\n",
    );
    if tools.manager == PackageManager::Pnpm {
        text.push_str("      - uses: pnpm/action-setup@v6\n");
    }
    text.push_str(
        "      - uses: actions/setup-node@v7\n        with:\n          node-version: lts/*\n",
    );
    match tools.manager {
        PackageManager::Pnpm => text.push_str("          cache: pnpm\n"),
        PackageManager::Npm => text.push_str("          cache: npm\n"),
        PackageManager::Yarn if tools.yarn_one => text.push_str("          cache: yarn\n"),
        PackageManager::Yarn => {
            text.push_str("      - run: npm install --global corepack && corepack enable\n");
        }
        PackageManager::Bun => text.push_str("      - uses: oven-sh/setup-bun@v2\n"),
        PackageManager::Nub | PackageManager::Aube => {
            let _ = writeln!(text, "      - run: {}", tools.setup().unwrap_or_default());
        }
    }
    let _ = write!(
        text,
        "      - uses: actions/cache@v6\n        with:\n          path: .axle/cache\n          key: axle-${{{{ runner.os }}}}-{shard}${{{{ github.sha }}}}\n          restore-keys: axle-${{{{ runner.os }}}}-{shard}\n",
    );
    let _ = writeln!(text, "      - run: {}", tools.install);
    if tools.global {
        text.push_str("      - run: npm install --global @axle-rs/axle\n");
    }
    let _ = write!(
        text,
        "      - run: {}\n        env:\n          AXLE_CACHE_DIR: ${{{{ github.workspace }}}}/.axle/cache\n          AXLE_SCM_BASE: ${{{{ github.event_name == 'push' && github.event.before || '' }}}}\n",
        guarded(run)
    );
    if jobs > 1 {
        let _ = writeln!(text, "          AXLE_SHARD: ${{{{ matrix.shard }}}}/{jobs}");
    }
    for secret in secrets {
        let _ = writeln!(text, "          {secret}: ${{{{ secrets.{secret} }}}}");
    }
    text
}

fn guarded(run: &str) -> String {
    let everything = run.trim_end_matches(AFFECTED);
    format!(
        "if [ -n \"$AXLE_SCM_BASE\" ] && ! git cat-file -e \"$AXLE_SCM_BASE^{{commit}}\" 2>/dev/null; then {everything}; else {run}; fi"
    )
}

fn gitlab(tools: &Tools, run: &str, jobs: usize) -> String {
    let mut text = String::from(
        "default:\n  image: node:lts\n\nvariables:\n  GIT_DEPTH: \"0\"\n  AXLE_CACHE_DIR: $CI_PROJECT_DIR/.axle/cache\n\nworkflow:\n  rules:\n    - if: $CI_PIPELINE_SOURCE == \"merge_request_event\"\n    - if: $CI_COMMIT_BRANCH == $CI_DEFAULT_BRANCH\n\naxle:\n",
    );
    let shard = if jobs > 1 {
        let _ = writeln!(text, "  parallel: {jobs}");
        "-$CI_NODE_INDEX"
    } else {
        ""
    };
    let _ = write!(
        text,
        "  cache:\n    key: axle-$CI_COMMIT_REF_SLUG{shard}\n    fallback_keys:\n      - axle-$CI_DEFAULT_BRANCH{shard}\n    paths:\n      - .axle/cache\n  script:\n"
    );
    for command in tools.commands() {
        let _ = writeln!(text, "    - {command}");
    }
    if jobs > 1 {
        text.push_str("    - export AXLE_SHARD=\"$CI_NODE_INDEX/$CI_NODE_TOTAL\"\n");
    }
    let _ = write!(
        text,
        "    - export AXLE_SCM_BASE=\"${{CI_MERGE_REQUEST_DIFF_BASE_SHA:-$CI_COMMIT_BEFORE_SHA}}\"\n    - {}\n",
        guarded(run)
    );
    text
}

fn bitbucket(tools: &Tools, run: &str, jobs: usize) -> String {
    let mut text = String::from(
        "image: node:lts\n\ndefinitions:\n  caches:\n    axle: .axle/cache\n  steps:\n    - step: &axle\n        name: Axle\n        clone:\n          depth: full\n        caches:\n          - axle\n        script:\n",
    );
    for command in tools.commands() {
        let _ = writeln!(text, "          - {command}");
    }
    text.push_str("          - export AXLE_CACHE_DIR=\"$BITBUCKET_CLONE_DIR/.axle/cache\"\n");
    if jobs > 1 {
        text.push_str(
            "          - export AXLE_SHARD=\"$((BITBUCKET_PARALLEL_STEP + 1))/$BITBUCKET_PARALLEL_STEP_COUNT\"\n",
        );
    }
    let _ = write!(
        text,
        "          - if [ -n \"$BITBUCKET_PR_DESTINATION_BRANCH\" ]; then git fetch origin \"+refs/heads/$BITBUCKET_PR_DESTINATION_BRANCH:refs/remotes/origin/$BITBUCKET_PR_DESTINATION_BRANCH\"; AXLE_SCM_BASE=\"origin/$BITBUCKET_PR_DESTINATION_BRANCH\" {run}; else {}; fi\n\npipelines:\n",
        run.trim_end_matches(AFFECTED)
    );
    let steps = if jobs > 1 {
        format!(
            "      - parallel:\n{}",
            "          - step: *axle\n".repeat(jobs)
        )
    } else {
        "      - step: *axle\n".to_owned()
    };
    let _ = write!(
        text,
        "  pull-requests:\n    \"**\":\n{steps}  branches:\n    main:\n{steps}"
    );
    text
}
