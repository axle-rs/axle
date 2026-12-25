use std::collections::BTreeMap;

use axle_release::{
    Bump, Entry, Group, Kind, Package, Planned, Prerelease, Problem, Unit, Version, change,
    change_file, changelog, collected, commit, date, identifier, locked, plan, prepended, ranged,
    replaced, section,
};

fn version(text: &str) -> Version {
    text.parse().expect("a version")
}

fn package(name: &str, at: &str, dependencies: &[&str]) -> Package {
    in_group(name, at, dependencies, 0)
}

fn in_group(name: &str, at: &str, dependencies: &[&str], group: usize) -> Package {
    Package {
        name: name.to_owned(),
        version: version(at),
        dependencies: dependencies.iter().map(|name| (*name).to_owned()).collect(),
        group,
    }
}

fn group(name: &str, fixed: bool, chosen: bool) -> Group {
    Group {
        name: name.to_owned(),
        fixed,
        chosen,
    }
}

fn wanted(units: &[(Unit, Entry)]) -> BTreeMap<Unit, Vec<Entry>> {
    let mut wanted: BTreeMap<Unit, Vec<Entry>> = BTreeMap::new();
    for (unit, entry) in units {
        wanted.entry(unit.clone()).or_default().push(entry.clone());
    }
    wanted
}

fn named(name: &str) -> Unit {
    Unit::Package(name.to_owned())
}

fn targets(planned: &[Planned]) -> Vec<String> {
    planned
        .iter()
        .map(|planned| format!("{} {}", planned.name, planned.to))
        .collect()
}

fn planned(
    packages: &[Package],
    groups: &[Group],
    wanted: BTreeMap<Unit, Vec<Entry>>,
    pre: &Prerelease,
) -> Vec<String> {
    targets(&plan(packages, groups, wanted, pre).expect("a plan"))
}

fn refused(packages: &[Package], wanted: BTreeMap<Unit, Vec<Entry>>, pre: &Prerelease) -> String {
    plan(packages, &[group("", false, true)], wanted, pre)
        .map_err(|Problem { message, .. }| message)
        .expect_err("a problem")
}

fn entry(bump: Bump, kind: Kind, text: &str) -> Entry {
    Entry {
        bump,
        kind,
        text: text.to_owned(),
    }
}

#[test]
fn reads_conventional_commits() {
    assert_eq!(
        commit("feat(ui): buttons take an icon"),
        Some(entry(Bump::Minor, Kind::Feature, "buttons take an icon"))
    );
    assert_eq!(
        commit("fix: round prices\n\nThey were off by a cent."),
        Some(entry(Bump::Patch, Kind::Fix, "round prices"))
    );
    assert_eq!(
        commit("perf: cache the parser").map(|entry| entry.bump),
        Some(Bump::Patch)
    );
    assert_eq!(
        commit("feat!: drop Node 20").map(|entry| (entry.bump, entry.kind)),
        Some((Bump::Major, Kind::Breaking))
    );
    assert_eq!(
        commit("refactor(api): split\n\nBREAKING CHANGE: the client is async")
            .map(|entry| entry.bump),
        Some(Bump::Major)
    );
    for ignored in [
        "chore: update deps",
        "docs: typo",
        "Merge branch 'main'",
        "feat:",
        "feat(ui: broken",
        "fix up the thing",
    ] {
        assert_eq!(commit(ignored), None, "{ignored}");
    }
}

#[test]
fn bumps_versions_the_way_0x_and_1x_expect() {
    let bumped = |from: &str, bump| version(from).bumped(bump).map(|to| to.to_string());
    assert_eq!(bumped("1.2.3", Bump::Major).as_deref(), Some("2.0.0"));
    assert_eq!(bumped("1.2.3", Bump::Minor).as_deref(), Some("1.3.0"));
    assert_eq!(bumped("1.2.3", Bump::Patch).as_deref(), Some("1.2.4"));
    assert_eq!(bumped("0.4.1", Bump::Major).as_deref(), Some("0.5.0"));
    assert_eq!(bumped("0.4.1", Bump::Minor).as_deref(), Some("0.4.2"));
    assert_eq!(
        bumped("1.2.3+build.7", Bump::Patch).as_deref(),
        Some("1.2.4")
    );
    assert_eq!(version("0.4.1").to_string(), "0.4.1");
    let highest = u64::MAX;
    assert_eq!(bumped(&format!("1.2.{highest}"), Bump::Patch), None);
    assert_eq!(bumped(&format!("1.{highest}.0"), Bump::Minor), None);
    assert_eq!(bumped(&format!("{highest}.0.0"), Bump::Major), None);
    assert_eq!(bumped(&format!("0.{highest}.3"), Bump::Major), None);
    assert_eq!(
        bumped(&format!("1.{highest}.0"), Bump::Major).as_deref(),
        Some("2.0.0")
    );
    for wrong in [
        "1.2",
        "1.2.3.4",
        "v1.2.3",
        "1..3",
        "",
        "01.2.3",
        "1.02.3",
        "1.2.3-",
        "1.2.3-beta..1",
        "1.2.3-01",
        "1.2.3-beta_1",
        "1.2.3+",
        "1.2.3+a..b",
        "1.2.3-é",
        "1.2.99999999999999999999",
    ] {
        assert!(wrong.parse::<Version>().is_err(), "{wrong}");
    }
}

#[test]
fn reads_and_orders_versions_as_semantic_versioning_says() {
    let ordered = [
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0-alpha.beta",
        "1.0.0-beta",
        "1.0.0-beta.2",
        "1.0.0-beta.11",
        "1.0.0-rc.1",
        "1.0.0",
        "1.0.1-0",
        "1.0.1",
        "1.1.0",
        "2.0.0",
    ];
    for pair in ordered.windows(2) {
        assert!(version(pair[0]) < version(pair[1]), "{pair:?}");
    }
    for text in [
        "1.0.0-0",
        "1.0.0-x-y-z.--",
        "1.0.0-0A.is.legal",
        "1.0.0+21AF26D3----117B344092BD",
        "1.0.0-alpha+001",
        "1.0.0-beta.11+exp.sha.5114f85",
        "0.0.0",
    ] {
        assert_eq!(version(text).to_string(), text);
    }
    assert_eq!(version("1.0.0+linux"), version("1.0.0+windows"));
    assert_eq!(
        version("1.0.0-rc.1+a").cmp(&version("1.0.0-rc.1+b")),
        std::cmp::Ordering::Equal
    );
    assert!(version("1.3.0-beta.1").is_pre_release());
    assert!(!version("1.3.0+build").is_pre_release());
    assert_eq!(version("1.3.0-beta.1").identifier(), Some("beta"));
    assert_eq!(version("1.3.0-1").identifier(), None);
    assert_eq!(version("1.3.0-beta.1+b").stable().to_string(), "1.3.0");
}

#[test]
fn makes_the_next_pre_release_and_graduates_it() {
    let pre = |from: &str, bump, name| {
        version(from)
            .pre_released(bump, name)
            .map(|to| to.to_string())
    };
    assert_eq!(
        pre("1.2.0", Bump::Minor, "beta").as_deref(),
        Some("1.3.0-beta.0")
    );
    assert_eq!(
        pre("1.2.0", Bump::Major, "alpha").as_deref(),
        Some("2.0.0-alpha.0")
    );
    assert_eq!(
        pre("1.3.0-beta.0", Bump::Patch, "beta").as_deref(),
        Some("1.3.0-beta.1")
    );
    assert_eq!(
        pre("1.3.0-beta.0", Bump::Minor, "beta").as_deref(),
        Some("1.3.0-beta.1")
    );
    assert_eq!(
        pre("1.3.0-beta.1", Bump::Major, "beta").as_deref(),
        Some("2.0.0-beta.0")
    );
    assert_eq!(
        pre("1.3.0-beta.4", Bump::Patch, "rc").as_deref(),
        Some("1.3.0-rc.0")
    );
    assert_eq!(
        pre("1.3.1-beta.0", Bump::Minor, "beta").as_deref(),
        Some("1.4.0-beta.0")
    );
    assert_eq!(
        pre("2.0.0-beta.3", Bump::Major, "beta").as_deref(),
        Some("2.0.0-beta.4")
    );
    assert_eq!(
        pre("0.5.0-beta.0", Bump::Major, "beta").as_deref(),
        Some("0.5.0-beta.1")
    );
    assert_eq!(
        pre("0.5.1-beta.0", Bump::Major, "beta").as_deref(),
        Some("0.6.0-beta.0")
    );
    assert_eq!(
        pre("1.3.0-beta", Bump::Patch, "beta").as_deref(),
        Some("1.3.0-beta.0")
    );
    assert_eq!(
        pre(&format!("1.3.0-beta.{}", u64::MAX), Bump::Patch, "beta"),
        None
    );
    let stable = |from: &str, bump| version(from).bumped(bump).map(|to| to.to_string());
    assert_eq!(
        stable("1.3.0-beta.2", Bump::Patch).as_deref(),
        Some("1.3.0")
    );
    assert_eq!(
        stable("1.3.0-beta.2", Bump::Minor).as_deref(),
        Some("1.3.0")
    );
    assert_eq!(
        stable("1.3.0-beta.2", Bump::Major).as_deref(),
        Some("2.0.0")
    );
    assert_eq!(stable("1.3.2-rc.0", Bump::Minor).as_deref(), Some("1.4.0"));

    for good in ["beta", "rc", "next", "canary-2", "V2a"] {
        assert_eq!(identifier(good), Ok(()), "{good}");
    }
    for wrong in [
        "", "1", "2beta", "-beta", "be.ta", "be_ta", "latest", "x", "X", "v", "v2", "vx",
    ] {
        assert!(identifier(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn plans_pre_releases_and_their_graduation() {
    let independent = [group("", false, true)];
    let fix = entry(Bump::Patch, Kind::Fix, "round prices");
    let feature = entry(Bump::Minor, Kind::Feature, "icons");
    let packages = [
        package("ui", "1.2.0", &[]),
        package("web", "2.1.0", &["ui"]),
    ];
    assert_eq!(
        planned(
            &packages,
            &independent,
            wanted(&[(named("ui"), feature)]),
            &Prerelease::Named("beta".to_owned())
        ),
        ["ui 1.3.0-beta.0", "web 2.1.1-beta.0"]
    );

    let packages = [
        package("ui", "1.3.0-beta.0", &[]),
        package("web", "2.1.0", &["ui"]),
        package("docs", "1.0.0-rc.1", &[]),
    ];
    assert_eq!(
        planned(
            &packages,
            &independent,
            wanted(&[(named("ui"), fix.clone())]),
            &Prerelease::Keep
        ),
        ["ui 1.3.0-beta.1", "web 2.1.1"]
    );
    assert_eq!(
        planned(&packages, &independent, BTreeMap::new(), &Prerelease::Keep),
        Vec::<String>::new()
    );
    let graduated = plan(
        &packages,
        &independent,
        wanted(&[(named("ui"), fix.clone())]),
        &Prerelease::Graduate,
    )
    .expect("a plan");
    assert_eq!(targets(&graduated), ["ui 1.3.0", "web 2.1.1", "docs 1.0.0"]);
    assert_eq!(graduated[2].entries, Vec::new());
    assert_eq!(graduated[1].entries[0].text, "Updated dependencies");

    let fixed = [group("", true, true)];
    let packages = [
        package("ui", "1.3.0-beta.2", &[]),
        package("web", "1.2.0", &[]),
    ];
    assert_eq!(
        planned(
            &packages,
            &fixed,
            wanted(&[(Unit::Group(0), fix.clone())]),
            &Prerelease::Keep
        ),
        ["ui 1.3.0-beta.3", "web 1.3.0-beta.3"]
    );
    assert_eq!(
        planned(&packages, &fixed, BTreeMap::new(), &Prerelease::Graduate),
        ["ui 1.3.0", "web 1.3.0"]
    );

    let one = |at: &str| [package("ui", at, &[])];
    assert_eq!(
        refused(
            &one("1.0.0-1"),
            wanted(&[(named("ui"), fix.clone())]),
            &Prerelease::Keep
        ),
        "ui is at 1.0.0-1, and axle release can't tell which pre-release comes next"
    );
    assert_eq!(
        refused(
            &one("1.3.0-beta.1"),
            wanted(&[(named("ui"), fix.clone())]),
            &Prerelease::Named("alpha".to_owned())
        ),
        "ui would go from 1.3.0-beta.1 down to 1.3.0-alpha.0"
    );
    assert_eq!(
        refused(
            &one(&format!("1.2.{}", u64::MAX)),
            wanted(&[(named("ui"), fix)]),
            &Prerelease::Keep
        ),
        format!("ui is at 1.2.{}, which can't go any higher", u64::MAX)
    );
}

#[test]
fn plans_release_groups_each_in_its_own_mode() {
    let packages = [
        in_group("util", "1.0.0", &[], 0),
        in_group("sdk-a", "3.0.0", &[], 1),
        in_group("sdk-b", "3.1.0", &["util"], 1),
        in_group("app", "0.2.0", &["sdk-a"], 0),
        in_group("cli", "5.0.0", &[], 2),
    ];
    let groups = [
        group("", false, true),
        group("sdk", true, true),
        group("tools", false, true),
    ];
    let feature = entry(Bump::Minor, Kind::Feature, "sum");
    let all = plan(
        &packages,
        &groups,
        wanted(&[(named("util"), feature.clone())]),
        &Prerelease::Keep,
    )
    .expect("a plan");
    assert_eq!(
        targets(&all),
        ["util 1.1.0", "sdk-a 3.1.1", "sdk-b 3.1.1", "app 0.2.1"]
    );
    assert_eq!(
        all.iter().map(|planned| planned.group).collect::<Vec<_>>(),
        [0, 1, 1, 0]
    );
    assert_eq!(all[1].entries, all[2].entries);

    let only_sdk = [
        group("", false, false),
        group("sdk", true, true),
        group("tools", false, false),
    ];
    assert_eq!(
        planned(
            &packages,
            &only_sdk,
            wanted(&[
                (named("util"), feature.clone()),
                (named("cli"), feature.clone()),
                (Unit::Group(1), entry(Bump::Major, Kind::Breaking, "async")),
            ]),
            &Prerelease::Named("next".to_owned())
        ),
        ["sdk-a 4.0.0-next.0", "sdk-b 4.0.0-next.0"]
    );
    assert_eq!(
        planned(
            &packages,
            &only_sdk,
            wanted(&[(named("util"), feature)]),
            &Prerelease::Keep
        ),
        Vec::<String>::new()
    );
}

#[test]
fn collects_the_pre_releases_into_the_stable_changelog() {
    let text = "# Changelog\n\n## 1.3.0-beta.1 (2026-12-05)\n\n### Fixes\n\n- round prices\n\n### Other changes\n\n- Updated dependencies\n\n## [1.3.0-beta.0] - 2026-12-01\n\n### Features\n\n- icons\n\n  With a size.\n\n### Other changes\n\n- Updated dependencies\n\n## 1.2.0 (2026-11-01)\n\n### Fixes\n\n- older\n";
    let late = entry(Bump::Patch, Kind::Fix, "late");
    let updated = entry(Bump::Patch, Kind::Other, "Updated dependencies");
    assert_eq!(
        collected(text, &[late.clone(), updated.clone()]),
        [
            entry(Bump::Minor, Kind::Feature, "icons\n\nWith a size."),
            updated,
            entry(Bump::Patch, Kind::Fix, "round prices"),
            late.clone(),
        ]
    );
    let stable = "# Changelog\n\n## 1.2.0 (2026-11-01)\n\n### Fixes\n\n- older\n";
    assert_eq!(
        collected(stable, &[late.clone(), late.clone()]),
        [late.clone(), late.clone()]
    );
    assert_eq!(
        collected("", std::slice::from_ref(&late)),
        std::slice::from_ref(&late)
    );

    let graduated = Planned {
        name: "ui".to_owned(),
        group: 0,
        from: version("1.3.0-beta.1"),
        to: version("1.3.0"),
        entries: collected(text, &[late]),
    };
    let section = changelog(&graduated, "2026-12-06");
    assert_eq!(
        section,
        "## 1.3.0 (2026-12-06)\n\n### Features\n\n- icons\n\n  With a size.\n\n### Fixes\n\n- round prices\n- late\n\n### Other changes\n\n- Updated dependencies\n"
    );
    assert_eq!(
        collected(&prepended(Some(text), &section), &[]),
        Vec::<Entry>::new()
    );
}

#[test]
fn reads_and_writes_change_files() {
    let packages = BTreeMap::from([
        ("@acme/ui".to_owned(), Bump::Minor),
        ("web".to_owned(), Bump::Patch),
    ]);
    let written = change_file(&packages, "Buttons take an icon.\n");
    assert_eq!(
        written,
        "---\n\"@acme/ui\": minor\n\"web\": patch\n---\n\nButtons take an icon.\n"
    );
    let read = change(&written.replace('\n', "\r\n")).expect("a change");
    assert_eq!(read.packages, packages);
    assert_eq!(read.text, "Buttons take an icon.");
    for wrong in [
        "no front matter",
        "---\nui: minor\n",
        "---\n---\n\ntext",
        "---\nui: huge\n---\n\ntext",
        "---\nui: minor\n---\n\n",
    ] {
        assert!(change(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn releases_dependents_and_fixed_versions() {
    let packages = [
        package("util", "1.0.0", &[]),
        package("ui", "0.3.0", &["util"]),
        package("web", "2.1.0", &["ui"]),
        package("docs", "1.0.0", &[]),
    ];
    let independent = [group("", false, true)];
    let sum = entry(Bump::Minor, Kind::Feature, "sum");
    let released = plan(
        &packages,
        &independent,
        wanted(&[(named("util"), sum.clone())]),
        &Prerelease::Keep,
    )
    .expect("a plan");
    assert_eq!(targets(&released), ["util 1.1.0", "ui 0.3.1", "web 2.1.1"]);
    assert_eq!(released[2].entries[0].text, "Updated dependencies");

    let fixed = [group("", true, true)];
    let released = plan(
        &packages,
        &fixed,
        wanted(&[(Unit::Group(0), sum)]),
        &Prerelease::Keep,
    )
    .expect("a plan");
    assert_eq!(released.len(), 4);
    assert!(
        released
            .iter()
            .all(|planned| planned.to == version("2.2.0"))
    );
    assert!(released.iter().all(|planned| planned.entries.len() == 1));
    assert_eq!(
        plan(&packages, &fixed, BTreeMap::new(), &Prerelease::Keep),
        Ok(Vec::new())
    );
}

#[test]
fn writes_changelog_sections_newest_first() {
    let planned = plan(
        &[package("ui", "1.0.0", &[])],
        &[group("", false, true)],
        BTreeMap::from([(
            named("ui"),
            vec![
                entry(Bump::Patch, Kind::Fix, "round prices"),
                entry(
                    Bump::Major,
                    Kind::Breaking,
                    "drop Node 20\n\nUse Node 22 or later.",
                ),
            ],
        )]),
        &Prerelease::Keep,
    )
    .expect("a plan");
    let section = changelog(&planned[0], "2026-12-05");
    assert_eq!(
        section,
        "## 2.0.0 (2026-12-05)\n\n### Breaking changes\n\n- drop Node 20\n\n  Use Node 22 or later.\n\n### Fixes\n\n- round prices\n"
    );
    assert_eq!(
        prepended(None, &section),
        format!("# Changelog\n\n{section}")
    );
    assert_eq!(
        prepended(
            Some("# Changelog\n\nIntro.\n\n## 1.0.0 (2026-01-01)\n\n- first\n"),
            "## 2.0.0\n"
        ),
        "# Changelog\n\nIntro.\n\n## 2.0.0\n\n## 1.0.0 (2026-01-01)\n\n- first\n"
    );
    assert_eq!(
        prepended(Some("# Notes\n"), "## 2.0.0\n"),
        "# Notes\n\n## 2.0.0\n"
    );
}

#[test]
fn updates_ranges_and_other_files() {
    let to = &version("2.0.0");
    assert_eq!(ranged("^1.4.0", to), Some("^2.0.0".to_owned()));
    assert_eq!(ranged("~1.4.0", to), Some("~2.0.0".to_owned()));
    assert_eq!(ranged("1.4.0", to), Some("2.0.0".to_owned()));
    let beta = &version("2.0.0-beta.0");
    assert_eq!(ranged("^1.4.0", beta), Some("^2.0.0-beta.0".to_owned()));
    assert_eq!(ranged("^2.0.0-alpha.3", to), Some("^2.0.0".to_owned()));
    assert_eq!(
        replaced(
            "version = \"2.0.0-beta.0\"\nnext = { version = \"2.0.0-beta.0.1\" }\n",
            beta,
            &version("2.0.0-beta.1")
        ),
        "version = \"2.0.0-beta.1\"\nnext = { version = \"2.0.0-beta.0.1\" }\n"
    );
    assert_eq!(
        replaced("version = \"2.0.0-beta.0\"\n", to, beta),
        "version = \"2.0.0-beta.0\"\n"
    );
    let lock = "version = 4\r\n\r\n[[package]]\r\nname = \"app\"\r\nversion = \"1.4.0\"\r\n\r\n[[package]]\r\nname = \"other\"\r\nversion = \"1.4.0\"\r\nsource = \"registry+https://example.com/index\"\r\n\r\n[[package]]\r\nname = \"older\"\r\nversion = \"1.3.0\"\r\n";
    assert_eq!(
        locked(lock, &version("1.4.0"), to),
        lock.replacen("1.4.0", "2.0.0", 1)
    );
    for kept in [
        "workspace:^",
        "*",
        ">=1.0.0",
        "^1.4",
        "latest",
        "npm:other@1.0.0",
    ] {
        assert_eq!(ranged(kept, to), None, "{kept}");
    }
    assert_eq!(
        replaced(
            "[workspace.package]\nversion = \"1.4.0\"\n\n[dependencies]\nlog = { version = \"11.4.0\" }\nsame = { version = \"1.4.0\" }\nother = \"1.4.0\"\n",
            &version("1.4.0"),
            to
        ),
        "[workspace.package]\nversion = \"2.0.0\"\n\n[dependencies]\nlog = { version = \"11.4.0\" }\nsame = { version = \"1.4.0\" }\nother = \"1.4.0\"\n"
    );
}

#[test]
fn finds_a_versions_section_and_todays_date() {
    let text = "# Changelog\n\n## 1.1.0 (2026-12-05)\n\n### Features\n\n- icons\n\n## 1.0.0 (2026-11-01)\n\n- first\n";
    assert_eq!(
        section(text, &version("1.1.0")),
        Some("### Features\n\n- icons".to_owned())
    );
    assert_eq!(section(text, &version("1.0.0")), Some("- first".to_owned()));
    assert_eq!(section(text, &version("1.0.1")), None);
    let beta = "## 1.2.0-beta.0 (2026-12-06)\n\n- early\n\n## 1.1.0 (2026-12-05)\n\n- icons\n";
    assert_eq!(
        section(beta, &version("1.2.0-beta.0")),
        Some("- early".to_owned())
    );
    assert_eq!(section(beta, &version("1.2.0")), None);
    assert_eq!(date(0), "1970-01-01");
    assert_eq!(date(1_796_428_800), "2026-12-05");
    assert_eq!(date(951_782_400), "2000-02-29");
    assert_eq!(Kind::of(Bump::Minor), Kind::Feature);
}

#[test]
fn handles_changelogs_and_change_files_as_people_write_them() {
    assert_eq!(
        prepended(Some("## 1.0.0\n\n- first\n"), "## 1.1.0\n\n- next\n"),
        "## 1.1.0\n\n- next\n\n## 1.0.0\n\n- first\n"
    );
    assert_eq!(
        prepended(Some("# Log\r\n\r\n## 1.0.0\r\n"), "## 1.1.0\n"),
        "# Log\r\n\r\n## 1.1.0\r\n\r\n## 1.0.0\r\n"
    );
    assert_eq!(
        section(
            "## [Unreleased]\n\n## [1.2.0] - 2026-12-05\n\n- icons\n",
            &version("1.2.0")
        ),
        Some("- icons".to_owned())
    );
    let parsed =
        change("\u{feff}--- \r\n\"ui\": minor\r\n---\r\n\r\nIcons.\r\n").expect("a change");
    assert_eq!(parsed.text, "Icons.");
    assert_eq!(parsed.packages.get("ui"), Some(&Bump::Minor));
    assert_eq!(
        change("---\nui: minor\n'ui': patch\n---\n\nIcons.\n").map(|parsed| parsed.text),
        Err("it names ui twice".to_owned())
    );
}
