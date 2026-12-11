use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use axle_cache::{
    Cache, Error, Limits, Mode, Outputs, Snapshot, Stored, Watch, folder, outputs, snapshot,
};
use axle_hash::{Inputs, Runtime, digest};
use axle_run::{Line, Stream};
use axle_test_utils::{TempDir, repo, write};

const NONE: [String; 0] = [];

fn inputs(task: &str, salt: &str) -> Inputs {
    Inputs {
        task: task.to_owned(),
        command: None,
        variant: None,
        arguments: vec![salt.to_owned()],
        files: BTreeMap::new(),
        uses: BTreeSet::new(),
        env: BTreeMap::new(),
        commands: BTreeMap::new(),
        dependencies: BTreeMap::new(),
        runtime: Runtime::new("pnpm", None),
    }
}

fn source() -> TempDir {
    repo(&[
        (
            ".gitignore",
            "dist/\ncoverage/\n.env.local\n*.tsbuildinfo\n",
        ),
        ("web/package.json", r#"{ "name": "web" }"#),
        ("web/src/index.ts", "export {}"),
        ("web/coverage/old.json", "{}"),
    ])
}

fn watched(root: &Path, outputs: &[String]) -> Snapshot {
    snapshot(Watch {
        root,
        folder: "web",
        skip: &[],
        outputs,
    })
    .expect("the folder is read")
}

fn found(root: &Path, declared: Option<&[&str]>, run: impl FnOnce()) -> Outputs {
    let made: Vec<String> = declared
        .unwrap_or_default()
        .iter()
        .map(|glob| (*glob).to_owned())
        .collect();
    let before = watched(root, &made);
    thread::sleep(Duration::from_millis(20));
    run();
    let after = watched(root, &made);
    let inputs = BTreeSet::from(["web/package.json".to_owned(), "web/src/index.ts".to_owned()]);
    outputs("web", declared, &inputs, &before, &after).expect("the outputs are found")
}

fn listed(outputs: &Outputs) -> Vec<&str> {
    outputs.files.keys().map(String::as_str).collect()
}

fn log() -> Vec<Line> {
    vec![
        Line {
            stream: Stream::Stdout,
            text: b"\x1b[32mbuilt\x1b[0m".to_vec(),
        },
        Line {
            stream: Stream::Stderr,
            text: Vec::new(),
        },
        Line {
            stream: Stream::Stdout,
            text: "done ✓".as_bytes().to_vec(),
        },
    ]
}

fn cache(dir: &TempDir) -> Cache {
    Cache::open(&dir.path().join("cache"), Mode::DEFAULT).expect("the cache opens")
}

fn store(cache: &Cache, root: &Path, inputs: &Inputs, outputs: &Outputs) {
    cache
        .store(
            root,
            &Stored {
                inputs,
                outputs,
                log: &log(),
                duration: Duration::from_millis(1500),
            },
        )
        .expect("the entry is stored");
}

fn contents(root: &Path, files: &[&str]) -> Vec<Option<Vec<u8>>> {
    files
        .iter()
        .map(|file| fs::read(root.join(file)).ok())
        .collect()
}

#[test]
fn finds_the_ignored_files_a_task_wrote_in_the_folders_it_touched() {
    let root = source();
    let outputs = found(root.path(), None, || {
        write(
            root.path(),
            &[
                ("web/dist/index.js", "built"),
                ("web/dist/nested/chunk.js", "chunk"),
                ("web/app.tsbuildinfo", "{}"),
                ("web/.env.local", "SECRET=1"),
            ],
        );
    });
    assert_eq!(
        listed(&outputs),
        [
            "web/app.tsbuildinfo",
            "web/dist/index.js",
            "web/dist/nested/chunk.js"
        ]
    );
    assert_eq!(outputs.removed, NONE);
    assert_eq!(outputs.changed_inputs, NONE);
}

#[test]
fn keeps_files_a_task_left_alone_in_a_folder_it_wrote_to() {
    let root = source();
    write(root.path(), &[("web/dist/kept.js", "from before")]);
    let outputs = found(root.path(), None, || {
        write(root.path(), &[("web/dist/index.js", "built")]);
    });
    assert_eq!(listed(&outputs), ["web/dist/index.js", "web/dist/kept.js"]);
}

#[test]
fn notices_a_task_that_changes_its_own_inputs() {
    let root = source();
    let outputs = found(root.path(), None, || {
        write(
            root.path(),
            &[
                ("web/src/index.ts", "export const formatted = 1"),
                ("web/src/new.ts", "x"),
            ],
        );
    });
    assert_eq!(
        outputs.changed_inputs,
        ["web/src/index.ts", "web/src/new.ts"]
    );
}

#[test]
fn takes_declared_outputs_with_files_left_out() {
    let root = source();
    write(root.path(), &[("web/dist/old.js", "kept")]);
    let outputs = found(root.path(), Some(&["dist/**", "!dist/**/*.map"]), || {
        write(
            root.path(),
            &[
                ("web/dist/index.js", "built"),
                ("web/dist/index.js.map", "{}"),
            ],
        );
        fs::remove_file(root.path().join("web/dist/old.js")).expect("the file is removed");
    });
    assert_eq!(listed(&outputs), ["web/dist/index.js"]);
    assert_eq!(outputs.removed, ["web/dist/old.js"]);
}

#[test]
fn takes_installed_folders_inside_declared_outputs() {
    let root = source();
    let outputs = found(root.path(), Some(&[".output/**"]), || {
        write(
            root.path(),
            &[
                ("web/.output/server/index.mjs", "server"),
                ("web/.output/server/node_modules/vue/index.mjs", "vue"),
                ("web/node_modules/vue/index.mjs", "installed"),
            ],
        );
    });
    assert_eq!(
        listed(&outputs),
        [
            "web/.output/server/index.mjs",
            "web/.output/server/node_modules/vue/index.mjs"
        ]
    );
}

#[test]
fn leaves_declared_outputs_git_doesnt_ignore_out_of_the_inputs() {
    let root = source();
    let outputs = found(root.path(), Some(&["out/**"]), || {
        write(root.path(), &[("web/out/index.js", "built")]);
    });
    assert_eq!(listed(&outputs), ["web/out/index.js"]);
    assert_eq!(outputs.changed_inputs, NONE);
}

#[test]
fn restores_exactly_what_the_task_made() {
    let root = source();
    let dir = tempfile_dir();
    let cache = cache(&dir);
    write(root.path(), &[("web/dist/stale.js", "old")]);
    let made = [
        "web/dist/index.js",
        "web/dist/nested/chunk.js",
        "web/dist/stale.js",
    ];
    let outputs = found(root.path(), None, || {
        write(
            root.path(),
            &[
                ("web/dist/index.js", "built"),
                ("web/dist/nested/chunk.js", "chunk"),
            ],
        );
        fs::remove_file(root.path().join("web/dist/stale.js")).expect("the file is removed");
        executable(&root.path().join("web/dist/index.js"));
    });
    let inputs = inputs("web#build", "one");
    store(&cache, root.path(), &inputs, &outputs);
    let expected = contents(root.path(), &made);
    fs::remove_dir_all(root.path().join("web/dist")).expect("the outputs are cleaned");
    write(root.path(), &[("web/dist/stale.js", "old")]);
    let entry = cache
        .find(&inputs.hash())
        .expect("the cache is read")
        .expect("the entry is found");
    assert_eq!(entry.log, log());
    assert_eq!(entry.meta.duration_ms, 1500);
    cache
        .restore(root.path(), &entry)
        .expect("the entry is restored");
    assert_eq!(contents(root.path(), &made), expected);
    #[cfg(unix)]
    assert!(is_executable(&root.path().join("web/dist/index.js")));
    #[cfg(unix)]
    assert!(!is_executable(
        &root.path().join("web/dist/nested/chunk.js")
    ));
    assert!(cache.in_place(root.path(), &entry));
}

#[cfg(unix)]
#[test]
fn restores_symbolic_links_as_links() {
    let root = source();
    let dir = tempfile_dir();
    let cache = cache(&dir);
    let outputs = found(root.path(), None, || {
        write(root.path(), &[("web/dist/index.js", "built")]);
        std::os::unix::fs::symlink("index.js", root.path().join("web/dist/latest.js"))
            .expect("the link is made");
    });
    let inputs = inputs("web#build", "links");
    store(&cache, root.path(), &inputs, &outputs);
    fs::remove_dir_all(root.path().join("web/dist")).expect("the outputs are cleaned");
    let entry = cache.find(&inputs.hash()).expect("read").expect("found");
    cache
        .restore(root.path(), &entry)
        .expect("the entry is restored");
    let link = root.path().join("web/dist/latest.js");
    assert_eq!(
        fs::read_link(&link).expect("it is a link"),
        Path::new("index.js")
    );
}

#[test]
fn notices_when_outputs_on_disk_differ_from_the_entry() {
    let root = source();
    let dir = tempfile_dir();
    let cache = cache(&dir);
    let outputs = found(root.path(), None, || {
        write(root.path(), &[("web/dist/index.js", "built")]);
    });
    let inputs = inputs("web#build", "place");
    store(&cache, root.path(), &inputs, &outputs);
    let entry = cache.find(&inputs.hash()).expect("read").expect("found");
    assert!(cache.in_place(root.path(), &entry));
    thread::sleep(Duration::from_millis(20));
    write(root.path(), &[("web/dist/index.js", "edited by hand")]);
    assert!(!cache.in_place(root.path(), &entry));
    let other = source();
    assert!(!cache.in_place(other.path(), &entry));
}

#[test]
fn remembers_the_last_run_of_each_task_in_each_checkout() {
    let root = source();
    let dir = tempfile_dir();
    let cache = cache(&dir);
    let empty = Outputs::default();
    store(&cache, root.path(), &inputs("web#build", "first"), &empty);
    store(&cache, root.path(), &inputs("web#build", "second"), &empty);
    let last = cache
        .last(root.path(), "web#build")
        .expect("the last run is remembered");
    assert_eq!(last.meta.inputs, inputs("web#build", "second"));
    assert_eq!(
        cache.last_ran(root.path(), "web#build").map(|ran| ran.meta),
        Some(last.meta)
    );
    assert!(cache.last(source().path(), "web#build").is_none());
    assert!(cache.last_ran(root.path(), "web#test").is_none());
    assert!(cache.last(root.path(), "web#test").is_none());
}

#[test]
fn dates_the_last_run_when_the_checkout_last_stored_or_restored_it() {
    let root = source();
    let dir = tempfile_dir();
    let cache = cache(&dir);
    store(
        &cache,
        root.path(),
        &inputs("web#build", "first"),
        &Outputs::default(),
    );
    let entry = cache.last(root.path(), "web#build").expect("stored");
    let stored = cache.last_ran(root.path(), "web#build").expect("ran").at;
    thread::sleep(Duration::from_millis(50));
    cache.restore(root.path(), &entry).expect("restored");
    let restored = cache.last_ran(root.path(), "web#build").expect("ran");
    assert!(restored.at > stored);
    assert_eq!(restored.meta, entry.meta);
}

#[test]
fn knows_a_checkout_however_its_path_is_spelled() {
    let root = source();
    let dir = tempfile_dir();
    let cache = cache(&dir);
    store(
        &cache,
        root.path(),
        &inputs("web#build", "spelled"),
        &Outputs::default(),
    );
    let roundabout = root.path().join("web").join("..");
    assert!(cache.last(&roundabout, "web#build").is_some());
}

#[test]
fn reads_and_writes_only_as_the_mode_allows() {
    let root = source();
    let dir = tempfile_dir();
    let folder = dir.path().join("cache");
    let empty = Outputs::default();
    let inputs = inputs("web#build", "modes");
    let open = |value: &str| {
        let (read, write) = match value {
            "local:rw" => (true, true),
            "local:r" => (true, false),
            "local:w" => (false, true),
            _ => (false, false),
        };
        Cache::open(&folder, Mode { read, write })
    };
    store(
        &open("local:r").expect("opens"),
        root.path(),
        &inputs,
        &empty,
    );
    assert!(
        open("local:rw")
            .expect("opens")
            .find(&inputs.hash())
            .expect("read")
            .is_none()
    );
    store(
        &open("local:w").expect("opens"),
        root.path(),
        &inputs,
        &empty,
    );
    assert!(
        open("local:w")
            .expect("opens")
            .find(&inputs.hash())
            .expect("read")
            .is_none()
    );
    assert!(
        open("none")
            .expect("opens")
            .find(&inputs.hash())
            .expect("read")
            .is_none()
    );
    assert!(
        open("local:r")
            .expect("opens")
            .find(&inputs.hash())
            .expect("read")
            .is_some()
    );
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for group in fs::read_dir(folder).expect("the folder exists") {
        for file in fs::read_dir(group.expect("a group").path()).expect("a group is read") {
            found.push(file.expect("a file").path());
        }
    }
    found
}

fn entry_files(folder: &Path) -> Vec<PathBuf> {
    files_in(&folder.join("entries"))
}

#[test]
fn reports_a_damaged_entry_and_removes_it() {
    let root = source();
    let dir = tempfile_dir();
    let cache = cache(&dir);
    let inputs = inputs("web#build", "damaged");
    store(&cache, root.path(), &inputs, &Outputs::default());
    let [path] = entry_files(cache.folder()).try_into().expect("one entry");
    fs::write(&path, b"not an entry").expect("the entry is overwritten");
    assert!(matches!(
        cache.find(&inputs.hash()),
        Err(Error::Damaged { .. })
    ));
    cache.remove(&inputs.hash());
    assert!(cache.find(&inputs.hash()).expect("read").is_none());
}

#[test]
fn forgets_a_record_whose_hash_isnt_a_hash() {
    let root = source();
    let dir = tempfile_dir();
    let cache = cache(&dir);
    store(
        &cache,
        root.path(),
        &inputs("web#build", "recorded"),
        &Outputs::default(),
    );
    let [record] = files_in(&cache.folder().join("checkouts"))
        .try_into()
        .expect("one record");
    for hash in ["", "é", "../../../elsewhere"] {
        let text = format!(r#"{{ "hash": "{hash}", "outputs": {{}}, "removed": [] }}"#);
        fs::write(&record, text).expect("the record is overwritten");
        assert!(cache.last(root.path(), "web#build").is_none(), "{hash}");
        assert!(cache.last_ran(root.path(), "web#build").is_none(), "{hash}");
    }
}

#[test]
fn stores_the_same_entry_from_two_runs_at_once() {
    let root = source();
    let dir = tempfile_dir();
    let inputs = inputs("web#build", "together");
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| store(&cache(&dir), root.path(), &inputs, &Outputs::default()));
        }
    });
    let entry = cache(&dir)
        .find(&inputs.hash())
        .expect("read")
        .expect("found");
    assert_eq!(entry.meta.inputs, inputs);
}

fn age(path: &Path, days: u64) {
    let used = SystemTime::now() - Duration::from_hours(24 * days);
    fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(used))
        .expect("the time is set");
}

#[test]
fn evicts_old_entries_then_the_least_recently_used_once_a_day() {
    let root = source();
    let dir = tempfile_dir();
    let cache = cache(&dir);
    for (salt, days) in [
        ("old", 20),
        ("older-used", 3),
        ("newer-used", 1),
        ("new", 0),
    ] {
        let inputs = inputs("web#build", salt);
        store(&cache, root.path(), &inputs, &Outputs::default());
        let path = entry_files(cache.folder())
            .into_iter()
            .find(|path| path.to_string_lossy().contains(inputs.hash().as_str()))
            .expect("the entry exists");
        age(&path, days);
    }
    let size = cache.status().expect("status").bytes / 4;
    let limits = Limits {
        age: Duration::from_hours(24 * 14),
        size: size * 2 + size / 2,
    };
    let removed = cache
        .evict(limits, SystemTime::now())
        .expect("eviction runs")
        .expect("eviction is due");
    assert_eq!(removed.entries, 2);
    let left = |salt| {
        cache
            .find(&inputs("web#build", salt).hash())
            .expect("read")
            .is_some()
    };
    assert_eq!(
        [
            left("old"),
            left("older-used"),
            left("newer-used"),
            left("new")
        ],
        [false, false, true, true]
    );
    assert_eq!(cache.evict(limits, SystemTime::now()).expect("runs"), None);
}

#[test]
fn evicts_leftover_temporary_files_and_records_of_old_checkouts() {
    let (gone, kept) = (source(), source());
    let dir = tempfile_dir();
    let cache = cache(&dir);
    let inputs = inputs("web#build", "checkouts");
    for root in [&gone, &kept] {
        store(&cache, root.path(), &inputs, &Outputs::default());
    }
    assert!(cache.contains(&inputs.hash()));
    let record = cache
        .folder()
        .join("checkouts")
        .join(digest(
            &fs::canonicalize(gone.path())
                .expect("the checkout exists")
                .display()
                .to_string(),
        ))
        .join(format!("{}.json", digest("web#build")));
    age(&record, 20);
    let temporary = cache.folder().join("temporary");
    write(
        &temporary,
        &[("leftover", "half an entry"), ("fresh", "being written")],
    );
    age(&temporary.join("leftover"), 2);
    cache
        .evict(Limits::default(), SystemTime::now())
        .expect("eviction runs");
    assert!(!temporary.join("leftover").exists());
    assert!(temporary.join("fresh").exists());
    assert!(cache.contains(&inputs.hash()));
    assert!(cache.last(gone.path(), "web#build").is_none());
    assert!(cache.last(kept.path(), "web#build").is_some());
}

#[test]
fn shows_its_status_and_cleans_everything_or_only_old_entries() {
    let root = source();
    let dir = tempfile_dir();
    let cache = cache(&dir);
    for salt in ["one", "two"] {
        store(
            &cache,
            root.path(),
            &inputs("web#build", salt),
            &Outputs::default(),
        );
    }
    let [first, _] = entry_files(cache.folder()).try_into().expect("two entries");
    age(&first, 10);
    let status = cache.status().expect("status");
    assert_eq!(status.entries, 2);
    assert!(status.bytes > 0);
    let removed = cache
        .clean(Some(Duration::from_hours(24 * 7)), SystemTime::now())
        .expect("cleaned");
    assert_eq!(removed.entries, 1);
    let removed = cache.clean(None, SystemTime::now()).expect("cleaned");
    assert_eq!(removed.entries, 1);
    assert_eq!(cache.status().expect("status").entries, 0);
    assert!(cache.last(root.path(), "web#build").is_none());
}

#[test]
fn finds_the_cache_folder() {
    let variables = |pairs: &'static [(&'static str, &'static str)]| {
        move |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    };
    assert_eq!(
        folder(variables(&[
            ("AXLE_CACHE_DIR", "/tmp/axle"),
            ("HOME", "/home/a")
        ])),
        Some(PathBuf::from("/tmp/axle"))
    );
    let expected = if cfg!(windows) {
        Some(
            Path::new("C:/Users/a/AppData/Local")
                .join("axle")
                .join("cache"),
        )
    } else if cfg!(target_os = "macos") {
        Some(PathBuf::from("/home/a/Library/Caches/axle"))
    } else {
        Some(PathBuf::from("/home/a/.cache/axle"))
    };
    assert_eq!(
        folder(variables(&[
            ("AXLE_CACHE_DIR", ""),
            ("HOME", "/home/a"),
            ("XDG_CACHE_HOME", "relative"),
            ("LOCALAPPDATA", "C:/Users/a/AppData/Local"),
        ])),
        expected
    );
}

fn tempfile_dir() -> TempDir {
    repo(&[])
}

#[cfg(unix)]
fn executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("the mode is set");
}

#[cfg(not(unix))]
const fn executable(_: &Path) {}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .expect("the file exists")
        .permissions()
        .mode()
        & 0o111
        != 0
}
