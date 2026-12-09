use std::collections::{HashMap, HashSet};

use axle_globwalk::is_glob;
use axle_repository::{Package, closest};
use globset::{GlobBuilder, GlobMatcher};

use super::{Error, Range, Warning};

pub(crate) struct Selection {
    pub(crate) packages: Vec<bool>,
    pub(crate) warnings: Vec<Warning>,
}

struct Selector<'a> {
    text: &'a str,
    excluded: bool,
    dependencies: bool,
    dependents: bool,
    target: Option<Target<'a>>,
    range: Option<Range>,
}

enum Target<'a> {
    Name(&'a str),
    Tag(&'a str),
    Names(GlobMatcher),
    Folders(GlobMatcher),
}

pub(crate) fn select(
    packages: &[Package],
    dependencies: &[Vec<usize>],
    filters: &[String],
    changed: &HashMap<Range, Vec<bool>>,
) -> Result<Selection, Error> {
    let selectors = parsed(filters)?;
    let dependents = crate::dependents(dependencies.iter());
    let everything = selectors.iter().all(|selector| selector.excluded);
    let mut selected = vec![everything; packages.len()];
    let mut warnings = Vec::new();
    for excluding in [false, true] {
        for selector in selectors.iter().filter(|it| it.excluded == excluding) {
            let mut matched = match &selector.target {
                Some(target) => matches(packages, target)?,
                None => (0..packages.len()).collect(),
            };
            if let Some(range) = &selector.range {
                let changed = changed.get(range).map_or(&[][..], Vec::as_slice);
                matched.retain(|&position| changed.get(position) == Some(&true));
            }
            if matched.is_empty() {
                warnings.push(Warning::UnmatchedFilter {
                    filter: selector.text.to_owned(),
                });
            }
            let mut all: HashSet<usize> = matched.iter().copied().collect();
            if selector.dependencies {
                all.extend(reach(&matched, dependencies));
            }
            if selector.dependents {
                all.extend(reach(&matched, &dependents));
            }
            for position in all {
                selected[position] = !excluding;
            }
        }
    }
    Ok(Selection {
        packages: selected,
        warnings,
    })
}

pub(crate) fn ranges(filters: &[String]) -> Result<Vec<Range>, Error> {
    let mut ranges: Vec<Range> = Vec::new();
    for range in parsed(filters)?
        .into_iter()
        .filter_map(|selector| selector.range)
    {
        if !ranges.contains(&range) {
            ranges.push(range);
        }
    }
    Ok(ranges)
}

fn parsed(filters: &[String]) -> Result<Vec<Selector<'_>>, Error> {
    filters.iter().map(|filter| parse(filter)).collect()
}

fn parse(text: &str) -> Result<Selector<'_>, Error> {
    let invalid = |reason: &str| Error::InvalidFilter {
        filter: text.to_owned(),
        reason: reason.to_owned(),
    };
    let (excluded, rest) = text
        .strip_prefix('!')
        .map_or((false, text), |rest| (true, rest));
    let (dependents, rest) = rest
        .strip_prefix("...")
        .map_or((false, rest), |rest| (true, rest));
    let (dependencies, rest) = rest
        .strip_suffix("...")
        .map_or((false, rest), |rest| (true, rest));
    let (rest, range) = match rest
        .strip_suffix(']')
        .and_then(|rest| rest.rsplit_once('['))
    {
        Some((rest, range)) => {
            let range = git_range(range).ok_or_else(|| {
                invalid("a Git range needs a branch, tag or commit on each side, such as [main] or [main...v2]")
            })?;
            (rest, Some(range))
        }
        None => (rest, None),
    };
    let target = match rest.strip_prefix('{') {
        Some(inner) => inner
            .strip_suffix('}')
            .ok_or_else(|| invalid("a { is never closed"))?,
        None => rest,
    };
    if target.is_empty() && range.is_none() {
        return Err(invalid("it names no package or folder"));
    }
    let glob = |pattern: &str, separator: bool| {
        GlobBuilder::new(pattern)
            .literal_separator(separator)
            .build()
            .map(|glob| glob.compile_matcher())
            .map_err(|error| invalid(&error.kind().to_string()))
    };
    let target = if target.is_empty() {
        None
    } else if let Some(tag) = target.strip_prefix("tag:") {
        if tag.is_empty() {
            return Err(invalid(
                "tag: needs the name of a tag, such as tag:frontend",
            ));
        }
        Some(Target::Tag(tag))
    } else if let Some(folder) = target.strip_prefix("./") {
        let folder = folder.trim_end_matches('/');
        Some(Target::Folders(glob(
            if folder.is_empty() { "." } else { folder },
            true,
        )?))
    } else if is_glob(target) {
        Some(Target::Names(glob(target, false)?))
    } else {
        Some(Target::Name(target))
    };
    Ok(Selector {
        text,
        excluded,
        dependencies,
        dependents,
        target,
        range,
    })
}

fn git_range(text: &str) -> Option<Range> {
    let (base, head) = match text.split_once("...") {
        Some((base, head)) => (base, Some(head)),
        None => (text, None),
    };
    let valid = |name: &str| !name.is_empty() && !name.contains(char::is_whitespace);
    (valid(base) && head.is_none_or(valid)).then(|| Range {
        base: base.to_owned(),
        head: head.map(str::to_owned),
    })
}

fn matches(packages: &[Package], target: &Target<'_>) -> Result<Vec<usize>, Error> {
    let matched = packages
        .iter()
        .enumerate()
        .filter(|(_, package)| match target {
            Target::Name(name) => package.name == *name,
            Target::Tag(tag) => package.tags.iter().any(|candidate| candidate == tag),
            Target::Names(glob) => glob.is_match(&package.name),
            Target::Folders(glob) => glob.is_match(package.path.as_str()),
        });
    let matched: Vec<usize> = matched.map(|(position, _)| position).collect();
    match target {
        Target::Name(name) if matched.is_empty() => Err(Error::UnknownPackage {
            name: (*name).to_owned(),
            closest: closest::to(name, packages.iter().map(|package| package.name.as_str())),
        }),
        _ => Ok(matched),
    }
}

pub(crate) fn reach(from: &[usize], edges: &[Vec<usize>]) -> HashSet<usize> {
    let mut seen = HashSet::new();
    let mut stack = from.to_vec();
    while let Some(position) = stack.pop() {
        if seen.insert(position) {
            stack.extend(&edges[position]);
        }
    }
    seen
}
