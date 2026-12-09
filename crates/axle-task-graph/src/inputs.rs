use axle_config::{Config, Expanded, Pattern, Scope};
use axle_globwalk::Matcher;
use axle_repository::Workspace;

#[derive(Debug)]
pub struct Inputs {
    groups: Vec<Group>,
    excludes: Matcher,
    pub outputs: bool,
    pub commands: Vec<String>,
}

#[derive(Debug)]
struct Group {
    owner: Option<usize>,
    folder: String,
    matcher: Matcher,
}

impl Inputs {
    pub(crate) fn new(
        workspace: &Workspace,
        expanded: &Expanded,
        package: Option<usize>,
        dependencies: &[usize],
    ) -> Self {
        let folder = |owner: Option<usize>| {
            owner
                .map_or("", |owner| {
                    axle_paths::prefix(workspace.packages[owner].path.as_str())
                })
                .to_owned()
        };
        let group = |scope: Scope, owner: Option<usize>| Group {
            owner,
            folder: folder(owner),
            matcher: matcher(expanded.patterns.iter().filter(|it| it.scope == scope)),
        };
        let mut groups = vec![group(Scope::Project, package), group(Scope::Root, None)];
        groups.extend(
            dependencies
                .iter()
                .map(|&dependency| group(Scope::Dependencies, Some(dependency))),
        );
        groups.retain(|group| !group.matcher.is_empty());
        Self {
            groups,
            excludes: Matcher::from_pairs(
                expanded
                    .patterns
                    .iter()
                    .filter(|it| it.scope == Scope::Root && it.exclude)
                    .map(|it| (it.glob.as_str(), false)),
            )
            .unwrap_or_default(),
            outputs: expanded.outputs,
            commands: expanded.commands.clone(),
        }
    }

    #[must_use]
    pub fn matches(&self, file: &str, owner: Option<usize>) -> bool {
        !self.excludes.matches(file)
            && self.groups.iter().any(|group| {
                (group.owner.is_none() || group.owner == owner)
                    && axle_paths::inside(file, &group.folder)
                        .is_some_and(|path| group.matcher.matches(path))
            })
    }

    #[must_use]
    pub fn owners(&self) -> Option<Vec<usize>> {
        self.groups.iter().map(|group| group.owner).collect()
    }
}

#[derive(Debug)]
pub struct Globals(Matcher);

impl Globals {
    #[must_use]
    pub fn of(config: &Config) -> Option<Self> {
        config
            .global_patterns()
            .map(|patterns| Self(matcher(patterns.iter())))
    }

    #[must_use]
    pub fn matches(&self, file: &str) -> bool {
        self.0.matches(file)
    }
}

fn matcher<'a>(patterns: impl Iterator<Item = &'a Pattern>) -> Matcher {
    Matcher::from_pairs(patterns.map(|pattern| (pattern.glob.as_str(), pattern.exclude)))
        .unwrap_or_default()
}
