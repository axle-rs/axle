use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use axle_cache::{Cache, Error, Mode, Stored, Watch, outputs, snapshot};
use axle_hash::{Inputs, Runtime};
use axle_test_utils::{TempDir, repo, write};

fn inputs(salt: &str) -> Inputs {
    Inputs {
        task: "web#build".to_owned(),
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
        (".gitignore", "dist/\n"),
        ("web/package.json", r#"{ "name": "web" }"#),
    ])
}

fn packed(root: &Path, cache: &Cache, inputs: &Inputs) -> Vec<u8> {
    let watch = || {
        snapshot(Watch {
            root,
            folder: "web",
            skip: &[],
            outputs: &[],
        })
        .expect("the folder is read")
    };
    let before = watch();
    std::thread::sleep(Duration::from_millis(20));
    write(root, &[("web/dist/index.js", "built")]);
    let after = watch();
    let found = outputs("web", None, &BTreeSet::new(), &before, &after).expect("outputs");
    let bytes = cache
        .pack(
            root,
            &Stored {
                inputs,
                outputs: &found,
                log: &[],
                duration: Duration::from_millis(10),
            },
        )
        .expect("the entry is packed");
    fs::remove_dir_all(root.join("web/dist")).expect("the outputs are cleaned");
    bytes
}

fn rewritten(
    bytes: &[u8],
    change: impl Fn(&str, &mut tar::Header, Vec<u8>) -> (String, Vec<u8>),
) -> Vec<u8> {
    let decoded = zstd::decode_all(bytes).expect("the entry decompresses");
    let mut archive = tar::Archive::new(decoded.as_slice());
    let mut builder = tar::Builder::new(Vec::new());
    for member in archive.entries().expect("the entry is a tar file") {
        let mut member = member.expect("a member");
        let name = member
            .path()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        let mut content = Vec::new();
        member.read_to_end(&mut content).expect("a member is read");
        let mut header = member.header().clone();
        let (name, content) = change(&name, &mut header, content);
        header.set_size(content.len() as u64);
        header.set_cksum();
        builder
            .append_data(&mut header, &name, content.as_slice())
            .expect("a member is written");
    }
    let tarred = builder.into_inner().expect("the tar file is finished");
    zstd::encode_all(tarred.as_slice(), 0).expect("the entry compresses")
}

fn renamed(name: &str, content: Vec<u8>, output: &str) -> Vec<u8> {
    if name == "meta.json" {
        String::from_utf8(content)
            .expect("text")
            .replace("web/dist/index.js", output)
            .into_bytes()
    } else {
        content
    }
}

fn refused(root: &Path, cache: &Cache, inputs: &Inputs, bytes: &[u8], reason: &str) {
    assert!(
        matches!(
            cache.import(root, &inputs.hash(), bytes),
            Err(Error::Damaged { reason: found, .. }) if found.contains(reason)
        ),
        "{reason}"
    );
    assert!(cache.find(&inputs.hash()).expect("read").is_none());
}

#[test]
fn restores_only_the_outputs_an_entry_lists() {
    let root = source();
    let dir = repo(&[]);
    let cache = Cache::open(&dir.path().join("cache"), Mode::DEFAULT).expect("opens");
    let inputs = inputs("unlisted");
    let bytes = rewritten(&packed(root.path(), &cache, &inputs), |name, _, content| {
        (name.replace("index.js", "other.js"), content)
    });
    refused(
        root.path(),
        &cache,
        &inputs,
        &bytes,
        "isn't one of its outputs",
    );
    assert!(!root.path().join("web/dist/other.js").exists());
}

#[test]
fn never_restores_into_git() {
    let root = source();
    let dir = repo(&[]);
    let cache = Cache::open(&dir.path().join("cache"), Mode::DEFAULT).expect("opens");
    let inputs = inputs("git");
    for git in [".git", ".git.", ".GIT "] {
        let hook = format!("{git}/hooks/post-checkout");
        let bytes = rewritten(&packed(root.path(), &cache, &inputs), |name, _, content| {
            (
                name.replace("web/dist/index.js", &hook),
                renamed(name, content, &hook),
            )
        });
        refused(
            root.path(),
            &cache,
            &inputs,
            &bytes,
            "outside the repository",
        );
    }
    assert!(!root.path().join(".git/hooks/post-checkout").exists());
}

#[test]
fn refuses_a_link_that_points_outside_the_repository() {
    let root = source();
    let dir = repo(&[]);
    let cache = Cache::open(&dir.path().join("cache"), Mode::DEFAULT).expect("opens");
    let inputs = inputs("link");
    let bytes = rewritten(
        &packed(root.path(), &cache, &inputs),
        |name, header, content| {
            if name.ends_with("index.js") {
                header.set_entry_type(tar::EntryType::Symlink);
                header
                    .set_link_name("../../../elsewhere")
                    .expect("a link target");
                return (name.to_owned(), Vec::new());
            }
            (name.to_owned(), content)
        },
    );
    refused(root.path(), &cache, &inputs, &bytes, "points outside");
}

#[test]
fn refuses_an_entry_that_names_a_file_outside_the_repository() {
    let root = source();
    let dir = repo(&[]);
    let cache = Cache::open(&dir.path().join("cache"), Mode::DEFAULT).expect("opens");
    let inputs = inputs("outside");
    let bytes = rewritten(&packed(root.path(), &cache, &inputs), |name, _, content| {
        (name.to_owned(), renamed(name, content, "../escaped.js"))
    });
    assert!(matches!(
        cache.import(root.path(), &inputs.hash(), &bytes),
        Err(Error::Damaged { reason, .. }) if reason.contains("outside the repository")
    ));
    assert!(!root.path().join("../escaped.js").exists());
    assert!(cache.find(&inputs.hash()).expect("read").is_none());
}

#[cfg(unix)]
#[test]
fn never_restores_through_a_linked_folder() {
    let root = source();
    let elsewhere = repo(&[]);
    let dir = repo(&[]);
    let cache = Cache::open(&dir.path().join("cache"), Mode::DEFAULT).expect("opens");
    let inputs = inputs("linked");
    let bytes = packed(root.path(), &cache, &inputs);
    std::os::unix::fs::symlink(elsewhere.path(), root.path().join("web/dist"))
        .expect("the link is made");
    assert!(matches!(
        cache.import(root.path(), &inputs.hash(), &bytes),
        Err(Error::Damaged { .. })
    ));
    assert!(!elsewhere.path().join("index.js").exists());
}

#[test]
fn a_read_only_cache_restores_an_imported_entry_without_keeping_it() {
    let root = source();
    let dir = repo(&[]);
    let folder = dir.path().join("cache");
    let writer = Cache::open(&folder, Mode::DEFAULT).expect("opens");
    let inputs = inputs("read-only");
    let bytes = packed(root.path(), &writer, &inputs);
    let reader = Cache::open(
        &folder,
        Mode {
            read: true,
            write: false,
        },
    )
    .expect("opens");
    reader
        .import(root.path(), &inputs.hash(), &bytes)
        .expect("the entry is restored");
    assert_eq!(
        fs::read_to_string(root.path().join("web/dist/index.js")).expect("restored"),
        "built"
    );
    assert!(writer.find(&inputs.hash()).expect("read").is_none());
}

#[test]
fn stops_unpacking_an_entry_that_grows_past_the_cache_size() {
    let root = source();
    let dir = repo(&[]);
    let cache = Cache::open(&dir.path().join("cache"), Mode::DEFAULT)
        .expect("opens")
        .unpacking_at_most(1_000_000);
    for (salt, member) in [("bomb", "files/web/dist/index.js"), ("log", "log")] {
        let inputs = inputs(salt);
        let bytes = rewritten(&packed(root.path(), &cache, &inputs), |name, _, content| {
            if name == member {
                (name.to_owned(), vec![0; 50_000_000])
            } else {
                (name.to_owned(), content)
            }
        });
        assert!(bytes.len() < 100_000, "{} bytes", bytes.len());
        assert!(
            matches!(
                cache.import(root.path(), &inputs.hash(), &bytes),
                Err(Error::TooLarge { .. })
            ),
            "{member}"
        );
        assert!(cache.find(&inputs.hash()).expect("read").is_none());
        assert!(!root.path().join("web/dist/index.js").exists(), "{member}");
    }
    let left = fs::read_dir(dir.path().join("cache/temporary"))
        .expect("the folder exists")
        .count();
    assert_eq!(left, 0);
    let inputs = inputs("fits");
    let bytes = packed(root.path(), &cache, &inputs);
    cache
        .import(root.path(), &inputs.hash(), &bytes)
        .expect("a small entry is restored");
}
