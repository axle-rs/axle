use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use axle_cache::{
    Azure, Bucket, Container, Failure, Folder, Http, KeyError, Keys, Mode, Remote, Removed, S3,
    Store, TIMEOUT, entry_path,
};
use axle_hash::{Hash, Inputs, Runtime};
use axle_test_utils::{AzureAccess, FakeAzure, repo};

const SECRET: &str = "a team secret that is long enough";
const OTHER: &str = "another secret that is long enough";

fn hash(salt: &str) -> Hash {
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
    .hash()
}

fn keys(signature: Option<&str>, encryption: Option<&str>) -> Keys {
    Keys::new(signature, encryption).expect("the keys are long enough")
}

#[test]
fn opens_what_it_seals_plain_signed_encrypted_and_both() {
    let hash = hash("round trip");
    let body = b"the entry's bytes".as_slice();
    for keys in [
        keys(None, None),
        keys(Some(SECRET), None),
        keys(None, Some(SECRET)),
        keys(Some(SECRET), Some(OTHER)),
    ] {
        let sealed = keys.seal(&hash, body).expect("seals");
        assert!(sealed.starts_with(b"AXLE"), "{keys:?}");
        assert_eq!(keys.open(&hash, &sealed).expect("opens"), body, "{keys:?}");
    }
    let encrypted = keys(None, Some(SECRET)).seal(&hash, body).expect("seals");
    assert!(
        !encrypted.windows(body.len()).any(|window| window == body),
        "the encrypted entry doesn't contain the plain bytes"
    );
}

#[test]
fn refuses_a_changed_byte_a_wrong_key_and_a_moved_hash() {
    let hash = hash("tamper");
    for keys in [keys(Some(SECRET), None), keys(None, Some(SECRET))] {
        let sealed = keys.seal(&hash, b"entry").expect("seals");
        let mut changed = sealed.clone();
        *changed.last_mut().expect("not empty") ^= 1;
        assert!(keys.open(&hash, &changed).is_err(), "{keys:?}");
        assert!(
            keys.open(&self::hash("moved"), &sealed).is_err(),
            "{keys:?}"
        );
    }
    let signed = keys(Some(SECRET), None)
        .seal(&hash, b"entry")
        .expect("seals");
    assert_eq!(
        keys(Some(OTHER), None).open(&hash, &signed),
        Err("its signature doesn't match".to_owned())
    );
    let encrypted = keys(None, Some(SECRET))
        .seal(&hash, b"entry")
        .expect("seals");
    assert!(keys(None, Some(OTHER)).open(&hash, &encrypted).is_err());
    assert_eq!(
        keys(None, None).open(&hash, &encrypted),
        Err("it's encrypted, and no encryption key is set".to_owned())
    );
    let plain = keys(None, None).seal(&hash, b"entry").expect("seals");
    assert_eq!(
        keys(Some(SECRET), None).open(&hash, &plain),
        Err("it isn't signed".to_owned())
    );
    assert_eq!(
        keys(None, Some(SECRET)).open(&hash, &plain),
        Err("it isn't encrypted".to_owned())
    );
    assert_eq!(
        keys(None, None).open(&hash, b"PK\x03\x04"),
        Err("it isn't an Axle cache entry".to_owned())
    );
}

#[test]
fn refuses_a_short_key() {
    assert_eq!(
        Keys::new(Some("short"), None).map(|_| ()),
        Err(KeyError::Signature)
    );
    assert_eq!(
        Keys::new(None, Some("short")).map(|_| ()),
        Err(KeyError::Encryption)
    );
}

#[test]
fn keeps_entries_in_a_folder_by_team() {
    let dir = repo(&[]);
    let web = Folder::new(dir.path(), "web", TIMEOUT);
    let docs = Folder::new(dir.path(), "docs", TIMEOUT);
    let hash = hash("folder");
    assert_eq!(web.get(&hash), Ok(None));
    web.put(&hash, b"entry").expect("stores");
    assert_eq!(web.get(&hash), Ok(Some(b"entry".to_vec())));
    assert_eq!(docs.get(&hash), Ok(None));
    let missing = Folder::new(&dir.path().join("missing"), "web", TIMEOUT);
    assert!(matches!(missing.get(&hash), Err(Failure::Unreachable(_))));
    assert!(matches!(
        missing.put(&hash, b"entry"),
        Err(Failure::Unreachable(_))
    ));
}

const WEEK: Duration = Duration::from_hours(7 * 24);
const FORTNIGHT: Duration = Duration::from_hours(14 * 24);

const fn removed(entries: usize, bytes: u64) -> Removed {
    Removed { entries, bytes }
}

fn fill(web: &dyn Store, docs: &dyn Store) -> [Hash; 3] {
    let stored = [hash("old"), hash("new"), hash("newer")];
    for (hash, bytes) in stored.iter().zip([&b"old"[..], b"new!", b"newer"]) {
        web.put(hash, bytes).expect("stores");
    }
    docs.put(&hash("docs"), b"docs").expect("stores");
    stored
}

fn cleaned(web: &dyn Store, docs: &dyn Store, stored: &[Hash; 3]) {
    assert_eq!(web.clean(Some(WEEK)), Ok(removed(1, 3)));
    assert_eq!(web.get(&stored[0]), Ok(None));
    assert_eq!(web.get(&stored[1]), Ok(Some(b"new!".to_vec())));
    assert_eq!(web.clean(None), Ok(removed(2, 9)));
    assert_eq!(web.get(&stored[2]), Ok(None));
    assert_eq!(docs.get(&hash("docs")), Ok(Some(b"docs".to_vec())));
}

#[test]
fn cleans_one_teams_entries_from_a_folder() {
    let dir = repo(&[]);
    let web = Folder::new(dir.path(), "web", TIMEOUT);
    let docs = Folder::new(dir.path(), "docs", TIMEOUT);
    let stored = fill(&web, &docs);
    let old = fs::File::options()
        .write(true)
        .open(entry_path(dir.path(), "web", &stored[0]))
        .expect("the entry is there");
    old.set_modified(SystemTime::now() - FORTNIGHT)
        .expect("the time changes");
    cleaned(&web, &docs, &stored);
    let missing = Folder::new(&dir.path().join("missing"), "web", TIMEOUT);
    assert!(matches!(missing.clean(None), Err(Failure::Unreachable(_))));
}

#[test]
fn cleans_one_teams_entries_from_a_bucket_page_by_page() {
    let fake = axle_test_utils::FakeS3::start();
    let variables = fake.variables();
    let read = |name: &str| {
        variables
            .iter()
            .find(|(found, _)| *found == name)
            .map(|(_, value)| value.clone())
    };
    let bucket = Arc::new(Bucket::new("s3://cache/axle/", TIMEOUT, read).expect("a bucket"));
    let web = S3::new(Arc::clone(&bucket), "web");
    let docs = S3::new(bucket, "docs");
    let stored = fill(&web, &docs);
    fake.backdate(&format!("/cache/axle/web/{}.axle", stored[0]), FORTNIGHT);
    cleaned(&web, &docs, &stored);
    assert_eq!(fake.unsigned(), 0);
}

#[test]
fn cleans_one_teams_entries_from_a_container_page_by_page() {
    for access in [AzureAccess::Key, AzureAccess::Signature] {
        let fake = FakeAzure::start(access);
        let variables = fake.variables();
        let read = |name: &str| {
            variables
                .iter()
                .find(|(found, _)| *found == name)
                .map(|(_, value)| value.clone())
        };
        let container = Arc::new(
            Container::new(&format!("{}/axle/", fake.url("cache")), TIMEOUT, read)
                .expect("a container"),
        );
        let web = Azure::new(Arc::clone(&container), "web");
        let docs = Azure::new(container, "docs");
        let stored = fill(&web, &docs);
        fake.backdate(
            &format!("/devstoreaccount1/cache/axle/web/{}.axle", stored[0]),
            FORTNIGHT,
        );
        cleaned(&web, &docs, &stored);
        assert_eq!(fake.refused(), 0, "{access:?}");
    }
}

#[derive(Debug, Default)]
struct Broken {
    calls: Mutex<usize>,
}

impl Store for Broken {
    fn get(&self, _: &Hash) -> Result<Option<Vec<u8>>, Failure> {
        *self.calls.lock().expect("not poisoned") += 1;
        Err(Failure::Unreachable("the network is down".to_owned()))
    }

    fn put(&self, _: &Hash, _: &[u8]) -> Result<(), Failure> {
        *self.calls.lock().expect("not poisoned") += 1;
        Err(Failure::Unreachable("the network is down".to_owned()))
    }

    fn clean(&self, _: Option<Duration>) -> Result<Removed, Failure> {
        Err(Failure::Unreachable("the network is down".to_owned()))
    }
}

#[test]
fn warns_once_and_leaves_an_unreachable_remote_out() {
    let broken = Arc::new(Broken::default());
    let remote = Remote::new(
        Arc::<Broken>::clone(&broken),
        Keys::default(),
        Mode::DEFAULT,
    );
    let first = remote.get(&hash("one"));
    let Err(Some(notice)) = first else {
        panic!("the first failure warns: {first:?}");
    };
    assert_eq!(notice.code, "remote-cache-unreachable");
    assert_eq!(remote.get(&hash("two")), Ok(None));
    assert!(!remote.upload(&hash("three"), b"entry".to_vec()));
    assert_eq!(remote.finish(Duration::from_secs(5)), []);
    assert_eq!(*broken.calls.lock().expect("not poisoned"), 1);
}

#[test]
fn uploads_in_the_background_and_only_when_allowed() {
    let dir = repo(&[]);
    let store = Arc::new(Folder::new(dir.path(), "default", TIMEOUT));
    let hash = hash("upload");
    let reading = Remote::new(
        Arc::<Folder>::clone(&store),
        Keys::default(),
        Mode {
            read: true,
            write: false,
        },
    );
    assert!(!reading.upload(&hash, b"entry".to_vec()));
    assert_eq!(reading.finish(Duration::from_secs(5)), []);
    assert_eq!(store.get(&hash), Ok(None));
    let writing = Remote::new(
        Arc::<Folder>::clone(&store),
        keys(Some(SECRET), None),
        Mode::DEFAULT,
    );
    assert!(writing.upload(&hash, b"entry".to_vec()));
    assert_eq!(writing.finish(Duration::from_secs(30)), []);
    assert_eq!(writing.get(&hash), Ok(Some(b"entry".to_vec())));
    let other = Remote::new(store, keys(Some(OTHER), None), Mode::DEFAULT);
    let refused = other.get(&hash);
    let Err(Some(notice)) = refused else {
        panic!("a wrong key is refused: {refused:?}");
    };
    assert_eq!(notice.code, "remote-cache-entry-refused");
    let files = fs::read_dir(dir.path().join("default"))
        .expect("the team's folder exists")
        .count();
    assert_eq!(files, 1);
}

#[test]
fn accepts_only_plain_team_names() {
    for good in ["default", "web", "team-1", "a.b_c"] {
        assert!(axle_cache::valid_team(good), "{good}");
    }
    for bad in [
        "",
        ".",
        "..",
        "../x",
        "a/b",
        r"a\b",
        ".hidden",
        "web.",
        "Web",
        "con",
        "nul",
        "aux",
        "prn",
        "com1",
        "lpt9",
        "nul.web",
        &"x".repeat(65),
    ] {
        assert!(!axle_cache::valid_team(bad), "{bad}");
    }
}

#[test]
fn keeps_entries_in_an_s3_bucket_with_signed_requests() {
    let fake = axle_test_utils::FakeS3::start();
    let variables = fake.variables();
    let read = |name: &str| {
        variables
            .iter()
            .find(|(found, _)| *found == name)
            .map(|(_, value)| value.clone())
    };
    let bucket = Arc::new(Bucket::new("s3://cache/axle/", TIMEOUT, read).expect("a bucket"));
    let web = S3::new(Arc::clone(&bucket), "web");
    let hash = hash("bucket");
    assert_eq!(web.get(&hash), Ok(None));
    web.put(&hash, b"entry").expect("stores");
    assert_eq!(web.get(&hash), Ok(Some(b"entry".to_vec())));
    assert_eq!(bucket.exists("web", &hash), Ok(true));
    assert_eq!(bucket.exists("docs", &hash), Ok(false));
    assert_eq!(fake.objects(), [format!("/cache/axle/web/{hash}.axle")]);
    assert_eq!(fake.unsigned(), 0);

    let anonymous = S3::new(
        Arc::new(
            Bucket::new("s3://cache", TIMEOUT, |name| {
                (name == "AWS_ENDPOINT_URL").then(|| fake.endpoint.clone())
            })
            .expect("a bucket"),
        ),
        "web",
    );
    assert!(matches!(anonymous.get(&hash), Err(Failure::Unreachable(_))));
    assert_eq!(fake.unsigned(), 1);
    assert!(Bucket::new("s3://", TIMEOUT, |_| None).is_err());
}

#[test]
fn keeps_entries_in_an_azure_container_with_signed_requests() {
    for access in [AzureAccess::Key, AzureAccess::Signature] {
        let fake = FakeAzure::start(access);
        let variables = fake.variables();
        let read = |name: &str| {
            variables
                .iter()
                .find(|(found, _)| *found == name)
                .map(|(_, value)| value.clone())
        };
        let container = Arc::new(
            Container::new(&format!("{}/axle/", fake.url("cache")), TIMEOUT, read)
                .expect("a container"),
        );
        let web = Azure::new(container, "web");
        let hash = hash("container");
        assert_eq!(web.get(&hash), Ok(None));
        web.put(&hash, b"entry").expect("stores");
        assert_eq!(web.get(&hash), Ok(Some(b"entry".to_vec())));
        assert_eq!(
            fake.blobs(),
            [format!("/devstoreaccount1/cache/axle/web/{hash}.axle")]
        );
        assert_eq!(fake.refused(), 0, "{access:?}");

        let anonymous = Azure::new(
            Arc::new(
                Container::new(&fake.url("cache"), TIMEOUT, |name| {
                    (name == "AZURE_STORAGE_ENDPOINT").then(|| fake.endpoint.clone())
                })
                .expect("a container"),
            ),
            "web",
        );
        assert!(matches!(anonymous.get(&hash), Err(Failure::Unreachable(_))));
        assert_eq!(fake.refused(), 1);
    }
    assert!(Container::new("azure://account", TIMEOUT, |_| None).is_err());
    assert!(
        Container::new("azure://account/cache", TIMEOUT, |name| {
            (name == "AZURE_STORAGE_KEY").then(|| "not base64!".to_owned())
        })
        .is_err()
    );
}

#[test]
fn gives_up_on_a_server_that_never_answers_and_carries_on_without_it() {
    let silent = axle_test_utils::Silent::start();
    let patience = Duration::from_millis(300);
    let started = Instant::now();
    let server = Http::new(&silent.url, "web", None, patience);
    assert!(
        matches!(server.get(&hash("silent")), Err(Failure::Unreachable(reason)) if reason.contains("gave no answer"))
    );
    assert!(matches!(
        server.put(&hash("silent"), b"entry"),
        Err(Failure::Unreachable(_))
    ));
    let bucket = Bucket::new("s3://cache", patience, |name| {
        (name == "AWS_ENDPOINT_URL").then(|| silent.url.clone())
    })
    .expect("a bucket");
    assert!(
        matches!(bucket.get("web", &hash("silent")), Err(Failure::Unreachable(reason)) if reason.contains("gave no answer"))
    );
    let remote = Remote::new(
        Arc::new(Http::new(&silent.url, "web", None, patience)),
        Keys::default(),
        Mode::DEFAULT,
    );
    let first = remote.get(&hash("one"));
    assert!(
        matches!(&first, Err(Some(notice)) if notice.code == "remote-cache-unreachable"),
        "{first:?}"
    );
    assert_eq!(remote.get(&hash("two")), Ok(None));
    assert!(!remote.upload(&hash("three"), b"entry".to_vec()));
    assert!(started.elapsed() < Duration::from_secs(10));
}
