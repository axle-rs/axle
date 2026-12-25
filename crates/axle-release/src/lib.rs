use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::hash::{Hash, Hasher};
use std::str::FromStr;

const BREAKING: &str = "BREAKING CHANGE:";
const BREAKING_DASHED: &str = "BREAKING-CHANGE:";
const UPDATED: &str = "Updated dependencies";
const FENCE: &str = "---";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Bump {
    Patch,
    Minor,
    Major,
}

impl FromStr for Bump {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "patch" => Ok(Self::Patch),
            "minor" => Ok(Self::Minor),
            "major" => Ok(Self::Major),
            other => Err(format!("{other} isn't patch, minor or major")),
        }
    }
}

impl fmt::Display for Bump {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Patch => "patch",
            Self::Minor => "minor",
            Self::Major => "major",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Identifier {
    Number(u64),
    Text(String),
}

impl fmt::Display for Identifier {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => write!(formatter, "{number}"),
            Self::Text(text) => formatter.write_str(text),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<Identifier>,
    pub build: Vec<String>,
}

impl Version {
    #[must_use]
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
            pre: Vec::new(),
            build: Vec::new(),
        }
    }

    #[must_use]
    pub const fn is_pre_release(&self) -> bool {
        !self.pre.is_empty()
    }

    #[must_use]
    pub const fn stable(&self) -> Self {
        Self::new(self.major, self.minor, self.patch)
    }

    #[must_use]
    pub fn identifier(&self) -> Option<&str> {
        match self.pre.first()? {
            Identifier::Text(text) => Some(text),
            Identifier::Number(_) => None,
        }
    }

    #[must_use]
    pub fn bumped(&self, bump: Bump) -> Option<Self> {
        if self.is_pre_release() && self.fits(bump) {
            return Some(self.stable());
        }
        Some(match self.effective(bump) {
            Bump::Major => Self::new(self.major.checked_add(1)?, 0, 0),
            Bump::Minor => Self::new(self.major, self.minor.checked_add(1)?, 0),
            Bump::Patch => Self::new(self.major, self.minor, self.patch.checked_add(1)?),
        })
    }

    #[must_use]
    pub fn pre_released(&self, bump: Bump, identifier: &str) -> Option<Self> {
        let stable = self.stable();
        let base = if self.is_pre_release() && self.fits(bump) {
            stable.clone()
        } else {
            stable.bumped(bump)?
        };
        let number = match self.pre.as_slice() {
            [Identifier::Text(text), Identifier::Number(number)]
                if base == stable && text == identifier =>
            {
                number.checked_add(1)?
            }
            _ => 0,
        };
        Some(Self {
            pre: vec![
                Identifier::Text(identifier.to_owned()),
                Identifier::Number(number),
            ],
            ..base
        })
    }

    const fn effective(&self, bump: Bump) -> Bump {
        match (self.major, bump) {
            (0, Bump::Major) => Bump::Minor,
            (0, _) => Bump::Patch,
            (_, bump) => bump,
        }
    }

    fn fits(&self, bump: Bump) -> bool {
        let made = if self.patch != 0 {
            Bump::Patch
        } else if self.minor != 0 && self.major != 0 {
            Bump::Minor
        } else {
            Bump::Major
        };
        self.effective(bump) <= made
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Version {}

impl Hash for Version {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.major, self.minor, self.patch, &self.pre).hash(state);
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl FromStr for Version {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let wrong = || format!("{text} isn't a version such as 1.2.3 or 1.2.3-beta.1");
        let number = |part: &str| {
            if part.is_empty()
                || !part.bytes().all(|byte| byte.is_ascii_digit())
                || (part.len() > 1 && part.starts_with('0'))
            {
                return None;
            }
            part.parse::<u64>().ok()
        };
        let allowed = |part: &str| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        };
        let trimmed = text.trim();
        let (rest, build) = trimmed
            .split_once('+')
            .map_or((trimmed, None), |(rest, build)| (rest, Some(build)));
        let (core, pre) = rest
            .split_once('-')
            .map_or((rest, None), |(core, pre)| (core, Some(pre)));
        let mut numbers = core.split('.').map(number);
        let (Some(Some(major)), Some(Some(minor)), Some(Some(patch)), None) = (
            numbers.next(),
            numbers.next(),
            numbers.next(),
            numbers.next(),
        ) else {
            return Err(wrong());
        };
        let mut version = Self::new(major, minor, patch);
        for part in pre.into_iter().flat_map(|pre| pre.split('.')) {
            if !allowed(part) {
                return Err(wrong());
            }
            version
                .pre
                .push(if part.bytes().all(|byte| byte.is_ascii_digit()) {
                    Identifier::Number(number(part).ok_or_else(wrong)?)
                } else {
                    Identifier::Text(part.to_owned())
                });
        }
        for part in build.into_iter().flat_map(|build| build.split('.')) {
            if !allowed(part) {
                return Err(wrong());
            }
            version.build.push(part.to_owned());
        }
        Ok(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)?;
        for (index, identifier) in self.pre.iter().enumerate() {
            let separator = if index == 0 { '-' } else { '.' };
            write!(formatter, "{separator}{identifier}")?;
        }
        if !self.build.is_empty() {
            write!(formatter, "+{}", self.build.join("."))?;
        }
        Ok(())
    }
}

pub fn identifier(text: &str) -> Result<(), String> {
    if !text.starts_with(|character: char| character.is_ascii_alphabetic())
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(format!(
            "{text} can't name a pre-release: it has to start with a letter and hold only letters, digits and -"
        ));
    }
    let range = text.trim_start_matches(['v', 'V']);
    if text == "latest"
        || range.is_empty()
        || range.eq_ignore_ascii_case("x")
        || range.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(format!(
            "{text} can't name a pre-release: npm would read it as latest or as a range of versions"
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Breaking,
    Feature,
    Fix,
    Other,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Breaking, Self::Feature, Self::Fix, Self::Other];

    #[must_use]
    pub const fn of(bump: Bump) -> Self {
        match bump {
            Bump::Major => Self::Breaking,
            Bump::Minor => Self::Feature,
            Bump::Patch => Self::Fix,
        }
    }

    const fn bump(self) -> Bump {
        match self {
            Self::Breaking => Bump::Major,
            Self::Feature => Bump::Minor,
            Self::Fix | Self::Other => Bump::Patch,
        }
    }

    const fn heading(self) -> &'static str {
        match self {
            Self::Breaking => "Breaking changes",
            Self::Feature => "Features",
            Self::Fix => "Fixes",
            Self::Other => "Other changes",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub bump: Bump,
    pub kind: Kind,
    pub text: String,
}

#[must_use]
pub fn commit(message: &str) -> Option<Entry> {
    let mut lines = message.lines();
    let subject = lines.next()?.trim();
    let (head, text) = subject.split_once(':')?;
    let text = text.trim();
    let bang = head.ends_with('!');
    let head = head.trim_end_matches('!');
    let kind = head.split_once('(').map_or(head, |(kind, _)| kind);
    if text.is_empty()
        || kind.is_empty()
        || !kind
            .chars()
            .all(|character| character.is_ascii_alphabetic())
        || (head.contains('(') && !head.ends_with(')'))
    {
        return None;
    }
    let footer = lines.any(|line| line.starts_with(BREAKING) || line.starts_with(BREAKING_DASHED));
    let (bump, kind) = if bang || footer {
        (Bump::Major, Kind::Breaking)
    } else {
        match kind.to_ascii_lowercase().as_str() {
            "feat" => (Bump::Minor, Kind::Feature),
            "fix" | "perf" => (Bump::Patch, Kind::Fix),
            _ => return None,
        }
    };
    Some(Entry {
        bump,
        kind,
        text: text.to_owned(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub packages: BTreeMap<String, Bump>,
    pub text: String,
}

pub fn change(text: &str) -> Result<Change, String> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some(FENCE) {
        return Err("it has to start with --- and the packages it changes".to_owned());
    }
    let mut packages = BTreeMap::new();
    let mut closed = false;
    for line in lines.by_ref() {
        if line.trim_end() == FENCE {
            closed = true;
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        let (name, bump) = line
            .rsplit_once(':')
            .ok_or_else(|| format!("{line} isn't a package and patch, minor or major"))?;
        let name = name.trim().trim_matches(['"', '\'']);
        let bump = bump.trim().trim_matches(['"', '\'']).parse()?;
        if packages.insert(name.to_owned(), bump).is_some() {
            return Err(format!("it names {name} twice"));
        }
    }
    if !closed {
        return Err("its list of packages has to end with ---".to_owned());
    }
    if packages.is_empty() {
        return Err("it doesn't name any package".to_owned());
    }
    let text = lines.collect::<Vec<_>>().join("\n").trim().to_owned();
    if text.is_empty() {
        return Err("it doesn't say what changed".to_owned());
    }
    Ok(Change { packages, text })
}

#[must_use]
pub fn change_file(packages: &BTreeMap<String, Bump>, text: &str) -> String {
    let mut written = format!("{FENCE}\n");
    for (name, bump) in packages {
        let _ = writeln!(written, "\"{name}\": {bump}");
    }
    let _ = write!(written, "{FENCE}\n\n{}\n", text.trim());
    written
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub version: Version,
    pub dependencies: Vec<String>,
    pub group: usize,
}

impl Package {
    #[must_use]
    pub fn unit(&self, groups: &[Group]) -> Unit {
        if groups.get(self.group).is_some_and(|group| group.fixed) {
            Unit::Group(self.group)
        } else {
            Unit::Package(self.name.clone())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub fixed: bool,
    pub chosen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unit {
    Group(usize),
    Package(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Prerelease {
    #[default]
    Keep,
    Named(String),
    Graduate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub name: String,
    pub group: usize,
    pub from: Version,
    pub to: Version,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub message: String,
    pub hint: String,
}

pub fn plan(
    packages: &[Package],
    groups: &[Group],
    mut wanted: BTreeMap<Unit, Vec<Entry>>,
    pre: &Prerelease,
) -> Result<Vec<Planned>, Problem> {
    let chosen = |package: &Package| groups.get(package.group).is_some_and(|group| group.chosen);
    let units: Vec<(Unit, &Package)> = packages
        .iter()
        .map(|package| (package.unit(groups), package))
        .collect();
    wanted.retain(|unit, entries| {
        !entries.is_empty()
            && units
                .iter()
                .any(|(found, package)| found == unit && chosen(package))
    });
    if *pre == Prerelease::Graduate {
        for (unit, package) in &units {
            if chosen(package) && package.version.is_pre_release() {
                wanted.entry(unit.clone()).or_default();
            }
        }
    }
    with_dependents(&units, &chosen, &mut wanted);
    let mut targets: BTreeMap<&Unit, Version> = BTreeMap::new();
    let mut planned = Vec::new();
    for (unit, package) in &units {
        let Some(entries) = wanted.get(unit) else {
            continue;
        };
        if !targets.contains_key(unit) {
            targets.insert(unit, target(unit, package, &units, groups, entries, pre)?);
        }
        planned.push(Planned {
            name: package.name.clone(),
            group: package.group,
            from: package.version.clone(),
            to: targets
                .get(unit)
                .cloned()
                .unwrap_or_else(|| package.version.clone()),
            entries: entries.clone(),
        });
    }
    Ok(planned)
}

fn with_dependents(
    units: &[(Unit, &Package)],
    chosen: &impl Fn(&Package) -> bool,
    wanted: &mut BTreeMap<Unit, Vec<Entry>>,
) {
    let mut waiting: Vec<Unit> = wanted.keys().cloned().collect();
    while let Some(unit) = waiting.pop() {
        let names: Vec<&str> = units
            .iter()
            .filter(|(found, _)| *found == unit)
            .map(|(_, package)| package.name.as_str())
            .collect();
        for (dependent, package) in units {
            if *dependent == unit
                || !chosen(package)
                || !package
                    .dependencies
                    .iter()
                    .any(|name| names.contains(&name.as_str()))
            {
                continue;
            }
            let fresh = !wanted.contains_key(dependent);
            let entries = wanted.entry(dependent.clone()).or_default();
            if !entries.iter().any(|entry| entry.text.starts_with(UPDATED)) {
                entries.push(Entry {
                    bump: Bump::Patch,
                    kind: Kind::Other,
                    text: UPDATED.to_owned(),
                });
            }
            if fresh {
                waiting.push(dependent.clone());
            }
        }
    }
}

fn target(
    unit: &Unit,
    package: &Package,
    units: &[(Unit, &Package)],
    groups: &[Group],
    entries: &[Entry],
    pre: &Prerelease,
) -> Result<Version, Problem> {
    let current = units
        .iter()
        .filter(|(found, _)| found == unit)
        .map(|(_, member)| &member.version)
        .max()
        .unwrap_or(&package.version);
    let label = match unit {
        Unit::Package(name) => name.as_str(),
        Unit::Group(index) => groups
            .get(*index)
            .map(|group| group.name.as_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("the repository"),
    };
    let bump = entries.iter().map(|entry| entry.bump).max();
    next(label, current, bump, pre)
}

fn next(
    label: &str,
    current: &Version,
    bump: Option<Bump>,
    pre: &Prerelease,
) -> Result<Version, Problem> {
    let bump = match (pre, bump) {
        (Prerelease::Graduate, None) => return Ok(current.stable()),
        (_, bump) => bump.unwrap_or(Bump::Patch),
    };
    let to = match pre {
        Prerelease::Named(identifier) => current.pre_released(bump, identifier),
        Prerelease::Keep if current.is_pre_release() => {
            let identifier = current.identifier().ok_or_else(|| Problem {
                message: format!(
                    "{label} is at {current}, and axle release can't tell which pre-release comes next"
                ),
                hint: "Run axle release --pre with a name such as beta for the next pre-release, or axle release --graduate for a stable version.".to_owned(),
            })?;
            current.pre_released(bump, identifier)
        }
        Prerelease::Keep | Prerelease::Graduate => current.bumped(bump),
    };
    let to = to.ok_or_else(|| Problem {
        message: format!("{label} is at {current}, which can't go any higher"),
        hint: "Its numbers are already the highest Axle can count to. Set a lower version by hand."
            .to_owned(),
    })?;
    if to <= *current {
        return Err(Problem {
            message: format!("{label} would go from {current} down to {to}"),
            hint: "Pre-release names are compared alphabetically, so pick one that sorts after the current one, such as rc after beta, or graduate with axle release --graduate.".to_owned(),
        });
    }
    Ok(to)
}

#[must_use]
pub fn collected(changelog: &str, entries: &[Entry]) -> Vec<Entry> {
    let mut sections: Vec<Vec<Entry>> = Vec::new();
    let mut kind = None;
    for line in changelog.lines().map(str::trim_end) {
        if let Some(heading) = line.strip_prefix("## ") {
            let version = heading
                .trim_start_matches('[')
                .split([' ', ']'])
                .next()
                .unwrap_or_default();
            if !version
                .parse::<Version>()
                .is_ok_and(|version| version.is_pre_release())
            {
                break;
            }
            sections.push(Vec::new());
            kind = None;
            continue;
        }
        let Some(section) = sections.last_mut() else {
            continue;
        };
        if let Some(heading) = line.strip_prefix("### ") {
            kind = Kind::ALL.into_iter().find(|kind| kind.heading() == heading);
        } else if let Some(kind) = kind {
            if let Some(text) = line.strip_prefix("- ") {
                section.push(Entry {
                    bump: kind.bump(),
                    kind,
                    text: text.to_owned(),
                });
            } else if let Some(entry) = section
                .last_mut()
                .filter(|_| line.is_empty() || line.starts_with("  "))
            {
                entry.text.push('\n');
                entry.text.push_str(line.strip_prefix("  ").unwrap_or(line));
            }
        }
    }
    if sections.is_empty() {
        return entries.to_vec();
    }
    let mut merged: Vec<Entry> = Vec::new();
    for entry in sections
        .into_iter()
        .rev()
        .flatten()
        .chain(entries.iter().cloned())
    {
        let entry = Entry {
            text: entry.text.trim_end().to_owned(),
            ..entry
        };
        if !merged.contains(&entry) {
            merged.push(entry);
        }
    }
    merged
}

#[must_use]
pub fn changelog(planned: &Planned, date: &str) -> String {
    let mut section = format!("## {} ({date})\n", planned.to);
    let mut kinds: Vec<Kind> = planned.entries.iter().map(|entry| entry.kind).collect();
    kinds.sort();
    kinds.dedup();
    if kinds.is_empty() {
        section.push_str("\nNo changes of its own.\n");
    }
    for kind in kinds {
        let _ = write!(section, "\n### {}\n\n", kind.heading());
        for entry in planned.entries.iter().filter(|entry| entry.kind == kind) {
            let mut lines = entry.text.lines();
            let _ = writeln!(section, "- {}", lines.next().unwrap_or_default());
            for line in lines {
                if line.trim().is_empty() {
                    section.push('\n');
                } else {
                    let _ = writeln!(section, "  {line}");
                }
            }
        }
    }
    section
}

#[must_use]
pub fn prepended(existing: Option<&str>, section: &str) -> String {
    let Some(existing) = existing.filter(|text| !text.trim().is_empty()) else {
        return format!("# Changelog\n\n{section}");
    };
    let newline = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let section = section.replace('\n', newline);
    let mut offset = 0;
    for line in existing.split_inclusive('\n') {
        if line.starts_with("## ") {
            return format!(
                "{}{section}{newline}{}",
                &existing[..offset],
                &existing[offset..]
            );
        }
        offset += line.len();
    }
    format!("{}{newline}{newline}{section}", existing.trim_end())
}

#[must_use]
pub fn ranged(range: &str, version: &Version) -> Option<String> {
    let prefix = range
        .find(|character: char| character.is_ascii_digit())
        .map(|at| &range[..at])?;
    if !["", "^", "~", "="].contains(&prefix) || range[prefix.len()..].parse::<Version>().is_err() {
        return None;
    }
    Some(format!("{prefix}{version}"))
}

#[must_use]
pub fn replaced(text: &str, from: &Version, to: &Version) -> String {
    let from = from.to_string();
    let to = to.to_string();
    let mut result = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let key = line
            .split(['=', ':'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !key.contains("version") {
            result.push_str(line);
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find(&from) {
            let before = rest[..at].chars().next_back();
            let after = rest[at + from.len()..].chars().next();
            let part = |character: Option<char>| {
                character.is_some_and(|character| character.is_ascii_digit() || character == '.')
            };
            result.push_str(&rest[..at]);
            let continued = after.is_some_and(|character| {
                character.is_ascii_alphanumeric() || character == '-' || character == '+'
            });
            result.push_str(if part(before) || part(after) || continued {
                &from
            } else {
                &to
            });
            rest = &rest[at + from.len()..];
        }
        result.push_str(rest);
    }
    result
}

#[must_use]
pub fn locked(text: &str, from: &Version, to: &Version) -> String {
    let current = format!("version = \"{from}\"");
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut result = String::with_capacity(text.len());
    let mut start = 0;
    while start < lines.len() {
        let end = lines[start + 1..]
            .iter()
            .position(|line| line.starts_with('['))
            .map_or(lines.len(), |next| start + 1 + next);
        let block = &lines[start..end];
        let own = block[0].trim_end() == "[[package]]"
            && !block.iter().any(|line| line.starts_with("source = "));
        for line in block {
            if own && line.trim_end() == current {
                result.push_str(&line.replacen(&from.to_string(), &to.to_string(), 1));
            } else {
                result.push_str(line);
            }
        }
        start = end;
    }
    result
}

#[must_use]
pub fn section(changelog: &str, version: &Version) -> Option<String> {
    let version = version.to_string();
    let heading = |line: &str| {
        let Some(rest) = line.strip_prefix("## ") else {
            return false;
        };
        let rest = rest.strip_prefix('[').unwrap_or(rest);
        rest.strip_prefix(version.as_str()).is_some_and(|after| {
            let after = after.strip_prefix(']').unwrap_or(after);
            after.is_empty() || after.starts_with(' ')
        })
    };
    let start = changelog
        .lines()
        .position(|line| heading(line.trim_end()))?;
    let body: Vec<&str> = changelog
        .lines()
        .skip(start + 1)
        .take_while(|line| !line.starts_with("## "))
        .map(str::trim_end)
        .collect();
    Some(body.join("\n").trim().to_owned())
}

#[must_use]
pub fn date(seconds: u64) -> String {
    let days = seconds / 86_400;
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
