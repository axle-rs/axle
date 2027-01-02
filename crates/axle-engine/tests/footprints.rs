use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use axle_cache::{Limits, Mode};
use axle_engine::caching::{self, Prepared, Settings};
use axle_hash::Footprint;
use axle_run::Reads;
use axle_task_graph::{Plan, Request};
use axle_test_utils::{TempDir, git_repo, write};

const TASK: &str = "web#build";
const READ: &str = "packages/web/index.js";
const UNREAD: &str = "packages/web/notes.md";

fn fixture() -> TempDir {
    git_repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "b" } }"#,
        ),
        (READ, "web"),
        (UNREAD, "notes"),
    ])
}

fn prepared(root: &Path, footprints: BTreeMap<String, Footprint>) -> (Plan, Prepared) {
    let mut workspace = axle_repository::discover(root).expect("the repository is found");
    let config = axle_engine::repository::configure(
        &mut workspace,
        axle_engine::repository::Plugins::Required,
    )
    .expect("it is configured");
    let request = Request {
        tasks: vec!["build".to_owned()],
        ..Request::default()
    };
    let plan = axle_task_graph::plan(&workspace, &config, &request).expect("a plan");
    let settings = Settings {
        mode: Mode {
            read: false,
            write: false,
        },
        strict: false,
        folder: None,
        limits: Limits::default(),
        remote: None,
        footprints: Some(footprints),
    };
    let prepared = caching::prepare(&workspace, &config, &plan, &request, &[], &settings)
        .expect("the run is prepared");
    (plan, prepared)
}

fn place(plan: &Plan) -> usize {
    plan.tasks
        .iter()
        .position(|task| task.id.to_string() == TASK)
        .expect("web#build is planned")
}

fn opened(root: &Path, files: &[&str]) -> BTreeSet<PathBuf> {
    let root = fs::canonicalize(root).expect("the root is found");
    files.iter().map(|file| root.join(file)).collect()
}

fn later() -> SystemTime {
    SystemTime::now() + Duration::from_secs(60)
}

fn recorded(dir: &TempDir) -> BTreeMap<String, Footprint> {
    let (plan, prepared) = prepared(dir.path(), BTreeMap::new());
    let footprints = prepared.footprints.expect("footprints are followed");
    let place = place(&plan);
    assert!(footprints.stores(place));
    footprints.seen(
        place,
        &opened(dir.path(), &[READ, "packages/web/dist/made.js"]),
        later(),
    );
    footprints.recorded()
}

#[test]
fn records_the_hashable_files_a_task_read() {
    let dir = fixture();
    let recorded = recorded(&dir);
    let footprint = &recorded[TASK];
    assert_eq!(footprint.read, BTreeSet::from([READ.to_owned()]));
    assert!(footprint.known.contains(UNREAD));
    assert_ne!(footprint.key, "");
}

#[test]
fn leaves_out_a_file_the_task_wrote_itself() {
    let dir = fixture();
    let (plan, prepared) = prepared(dir.path(), BTreeMap::new());
    let footprints = prepared.footprints.expect("footprints are followed");
    footprints.seen(
        place(&plan),
        &opened(dir.path(), &[READ]),
        SystemTime::UNIX_EPOCH,
    );
    assert!(footprints.recorded()[TASK].read.is_empty());
}

#[test]
fn keeps_the_hash_when_a_file_outside_the_footprint_changes() {
    let dir = fixture();
    let recorded = recorded(&dir);
    let hash = |dir: &TempDir| {
        let (plan, prepared) = prepared(dir.path(), recorded.clone());
        prepared.tasks[place(&plan)].hash().cloned()
    };
    let before = hash(&dir);
    write(dir.path(), &[(UNREAD, "changed")]);
    assert_eq!(before, hash(&dir));
    write(dir.path(), &[(READ, "changed")]);
    assert_ne!(before, hash(&dir));
}

#[test]
fn stores_a_narrowed_task_only_when_its_reads_are_in_its_hash() {
    let dir = fixture();
    let recorded = recorded(&dir);
    let (plan, prepared) = prepared(dir.path(), recorded);
    let footprints = prepared.footprints.expect("footprints are followed");
    let place = place(&plan);
    assert!(!footprints.stores(place));
    footprints.seen(place, &opened(dir.path(), &[READ]), later());
    assert!(footprints.stores(place));
    footprints.seen(place, &opened(dir.path(), &[READ, UNREAD]), later());
    assert!(!footprints.stores(place));
    assert!(footprints.recorded()[TASK].read.contains(UNREAD));
}
