use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use axle_cache::{Access as Allowed, Failure, Http, Removed, Store, TIMEOUT};
use axle_hash::Hash;
use axle_server::{Config, Evicted, Folder, Running, Storage};
use axle_test_utils::{TempDir, repo};

const WRITER: &str = "ci-token-0123456789";
const READER: &str = "dev-token-0123456789";

fn hash(character: char) -> Hash {
    Hash::parse(&character.to_string().repeat(64)).expect("a valid hash")
}

fn config(storage: &Path, extra: &[(&str, &str)]) -> Result<Config, String> {
    let mut variables: HashMap<&str, String> = HashMap::from([
        ("AXLE_SERVER_ADDRESS", "127.0.0.1:0".to_owned()),
        ("AXLE_SERVER_STORAGE", storage.display().to_string()),
        (
            "AXLE_SERVER_TOKENS",
            format!("ci:rw:{WRITER},dev:r:{READER}"),
        ),
    ]);
    for (name, value) in extra {
        variables.insert(name, (*value).to_owned());
    }
    Config::from_env(|name| variables.get(name).cloned())
}

fn server(extra: &[(&str, &str)]) -> (TempDir, Running) {
    let storage = repo(&[]);
    let running = axle_server::spawn(config(storage.path(), extra).expect("a valid config"))
        .expect("the server starts");
    (storage, running)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into()
}

#[test]
fn stores_and_serves_entries_through_the_client() {
    let (_storage, running) = server(&[]);
    let writer = Http::new(&running.url(), "web", Some(WRITER.to_owned()), TIMEOUT);
    let reader = Http::new(&running.url(), "web", Some(READER.to_owned()), TIMEOUT);
    let other_team = Http::new(&running.url(), "docs", Some(WRITER.to_owned()), TIMEOUT);
    assert_eq!(writer.access(), Ok(Allowed::ReadWrite));
    assert_eq!(reader.access(), Ok(Allowed::Read));
    assert_eq!(reader.get(&hash('a')), Ok(None));
    writer.put(&hash('a'), b"entry").expect("stored");
    assert_eq!(reader.get(&hash('a')), Ok(Some(b"entry".to_vec())));
    assert_eq!(other_team.get(&hash('a')), Ok(None));
    assert!(matches!(
        reader.put(&hash('b'), b"entry"),
        Err(Failure::ReadOnly)
    ));
    let stranger = Http::new(
        &running.url(),
        "web",
        Some("wrong-token-0123456789".to_owned()),
        TIMEOUT,
    );
    assert!(
        matches!(stranger.access(), Err(Failure::Unreachable(reason)) if reason.contains("refused the token"))
    );
    let anonymous = Http::new(&running.url(), "web", None, TIMEOUT);
    assert!(anonymous.get(&hash('a')).is_err());
}

#[test]
fn keeps_a_token_to_its_teams() {
    let (_storage, running) = server(&[(
        "AXLE_SERVER_TOKENS",
        &format!("ci:rw:{WRITER},web:rw@web+docs:{READER}"),
    )]);
    let client =
        |team: &str, token: &str| Http::new(&running.url(), team, Some(token.to_owned()), TIMEOUT);
    for team in ["web", "docs"] {
        assert_eq!(client(team, READER).access(), Ok(Allowed::ReadWrite));
        client(team, READER)
            .put(&hash('a'), b"entry")
            .expect("stored");
    }
    let elsewhere = client("api", READER);
    for refused in [
        elsewhere.access().map(|_| ()),
        elsewhere.get(&hash('a')).map(|_| ()),
        elsewhere.put(&hash('a'), b"entry"),
    ] {
        assert!(
            matches!(&refused, Err(Failure::Unreachable(reason)) if reason.contains("may not use the team api")),
            "{refused:?}"
        );
    }
    assert_eq!(client("api", WRITER).get(&hash('a')), Ok(None));
    let mut answer = agent()
        .get(format!("{}/v1/cache/{}?team=api", running.url(), hash('a')))
        .header("Authorization", format!("Bearer {READER}"))
        .call()
        .expect("answers");
    assert_eq!(answer.status(), 403);
    let body: serde_json::Value = answer.body_mut().read_json().expect("JSON");
    assert_eq!(body["error"], "the token may not use the team api");
}

#[test]
fn closes_a_connection_that_is_slow_to_send_its_headers() {
    use std::io::{Read, Write};

    let storage = repo(&[]);
    let mut config = config(storage.path(), &[]).expect("a valid config");
    config.header_timeout = Duration::from_millis(200);
    let running = axle_server::spawn(config).expect("the server starts");
    let mut stream = std::net::TcpStream::connect(running.address).expect("connects");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a timeout is set");
    write!(stream, "GET /v1/health HTTP/1.1\r\nHost: localhost\r\n").expect("sends");
    let started = std::time::Instant::now();
    let mut answer = Vec::new();
    stream
        .read_to_end(&mut answer)
        .expect("the server closes the connection");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!String::from_utf8_lossy(&answer).contains("200 OK"));
}

#[test]
fn serves_no_more_connections_than_its_cap() {
    let storage = repo(&[]);
    let mut config = config(storage.path(), &[]).expect("a valid config");
    config.max_connections = 1;
    let running = axle_server::spawn(config).expect("the server starts");
    let reader = |patience| Http::new(&running.url(), "web", Some(READER.to_owned()), patience);
    assert_eq!(reader(TIMEOUT).get(&hash('a')), Ok(None));
    let idle = std::net::TcpStream::connect(running.address).expect("connects");
    std::thread::sleep(Duration::from_millis(200));
    assert!(matches!(
        reader(Duration::from_millis(500)).get(&hash('a')),
        Err(Failure::Unreachable(reason)) if reason.contains("gave no answer")
    ));
    drop(idle);
    assert_eq!(reader(TIMEOUT).get(&hash('a')), Ok(None));
}

#[test]
fn answers_health_without_a_token_and_heads_with_one() {
    let (_storage, running) = server(&[]);
    let agent = agent();
    let mut health = agent
        .get(format!("{}/v1/health", running.url()))
        .call()
        .expect("answers");
    assert_eq!(health.status(), 200);
    let body: serde_json::Value = health.body_mut().read_json().expect("JSON");
    assert_eq!(body["status"], "ok");
    Http::new(&running.url(), "default", Some(WRITER.to_owned()), TIMEOUT)
        .put(&hash('c'), b"entry")
        .expect("stored");
    let head = |which: char| {
        agent
            .head(format!("{}/v1/cache/{}", running.url(), hash(which)))
            .header("Authorization", format!("Bearer {READER}"))
            .call()
            .expect("answers")
            .status()
    };
    assert_eq!(head('c'), 200);
    assert_eq!(head('d'), 404);
}

#[test]
fn refuses_bad_hashes_bad_teams_and_large_entries() {
    let (_storage, running) = server(&[("AXLE_SERVER_MAX_ENTRY", "1KB")]);
    let agent = agent();
    let status = |path: &str| {
        agent
            .get(format!("{}{path}", running.url()))
            .header("Authorization", format!("Bearer {READER}"))
            .call()
            .expect("answers")
            .status()
    };
    assert_eq!(status("/v1/cache/abc"), 400);
    assert_eq!(status(&format!("/v1/cache/{}", "G".repeat(64))), 400);
    assert_eq!(status(&format!("/v1/cache/{}?team=..", hash('e'))), 400);
    assert_eq!(status("/v1/status?team=a%2Fb"), 400);
    let writer = Http::new(&running.url(), "default", Some(WRITER.to_owned()), TIMEOUT);
    assert!(matches!(
        writer.put(&hash('f'), &vec![0; 2_000]),
        Err(Failure::Rejected(_))
    ));
    writer
        .put(&hash('f'), &[0; 500])
        .expect("a small entry fits");
}

#[test]
fn an_open_server_needs_no_token_and_a_closed_one_refuses_to_start() {
    let storage = repo(&[]);
    let closed = config(storage.path(), &[("AXLE_SERVER_TOKENS", "")]);
    assert!(closed.is_err_and(|message| message.contains("AXLE_SERVER_OPEN")));
    let (_storage, running) = server(&[("AXLE_SERVER_TOKENS", ""), ("AXLE_SERVER_OPEN", "1")]);
    let anyone = Http::new(&running.url(), "default", None, TIMEOUT);
    assert_eq!(anyone.access(), Ok(Allowed::ReadWrite));
    anyone.put(&hash('9'), b"entry").expect("stored");
    let both = config(storage.path(), &[("AXLE_SERVER_OPEN", "1")]);
    assert!(both.is_err_and(|message| message.contains("set only one")));
    let unclear = config(
        storage.path(),
        &[("AXLE_SERVER_TOKENS", ""), ("AXLE_SERVER_OPEN", "yes")],
    );
    assert!(unclear.is_err_and(|message| message.contains("must be 1 or 0")));
}

#[test]
fn refuses_an_upload_without_a_token_before_reading_it() {
    let (storage, running) = server(&[("AXLE_SERVER_MAX_ENTRY", "1KB")]);
    let agent = agent();
    let url = format!("{}/v1/cache/{}", running.url(), hash('8'));
    let anonymous = agent.put(&url).send(&vec![0_u8; 4_000]).expect("answers");
    assert_eq!(anonymous.status(), 401);
    let reader = agent
        .put(&url)
        .header("Authorization", format!("Bearer {READER}"))
        .send(&vec![0_u8; 4_000])
        .expect("answers");
    assert_eq!(reader.status(), 403);
    let folder = Folder::new(storage.path()).expect("a folder");
    assert!(!folder.exists("default", &hash('8')).expect("readable"));
}

#[test]
fn reads_its_settings_or_says_what_is_wrong() {
    let storage = repo(&[]);
    for (name, value, says) in [
        ("AXLE_SERVER_TOKENS", "ci:rw", "name:access:token"),
        (
            "AXLE_SERVER_TOKENS",
            "ci:x:0123456789abcdef",
            "other than r or rw",
        ),
        ("AXLE_SERVER_TOKENS", "ci:rw:short", "shorter than 16"),
        (
            "AXLE_SERVER_TOKENS",
            "ci:rw:0123456789abcdef,ci:r:0123456789abcdefg",
            "twice",
        ),
        (
            "AXLE_SERVER_TOKENS",
            "ci:rw@:0123456789abcdef",
            "isn't a valid team",
        ),
        (
            "AXLE_SERVER_TOKENS",
            "ci:rw@web+a/b:0123456789abcdef",
            "\"a/b\"",
        ),
        (
            "AXLE_SERVER_TOKENS",
            "ci:x@web:0123456789abcdef",
            "other than r or rw",
        ),
        ("AXLE_SERVER_HEADER_TIMEOUT", "soon", "30s or 2m"),
        ("AXLE_SERVER_MAX_CONNECTIONS", "0", "above zero"),
        ("AXLE_SERVER_MAX_AGE", "2w", "14d or 12h"),
        ("AXLE_SERVER_MAX_SIZE", "lots", "100GB"),
        ("AXLE_SERVER_ADDRESS", "here", "0.0.0.0:8080"),
    ] {
        let message = config(storage.path(), &[(name, value)]).expect_err(value);
        assert!(message.contains(says), "{message}");
    }
    let config = config(
        storage.path(),
        &[
            ("AXLE_SERVER_MAX_AGE", "12h"),
            ("AXLE_SERVER_MAX_SIZE", "2GB"),
            ("AXLE_SERVER_HEADER_TIMEOUT", "45s"),
            ("AXLE_SERVER_MAX_CONNECTIONS", "64"),
            (
                "AXLE_SERVER_TOKENS",
                &format!("ci:rw:{WRITER},dev:r@web+docs:{READER}"),
            ),
        ],
    )
    .expect("valid");
    assert_eq!(config.max_age, Duration::from_hours(12));
    assert_eq!(config.max_size, 2_000_000_000);
    assert_eq!(config.header_timeout, Duration::from_secs(45));
    assert_eq!(config.max_connections, 64);
    assert_eq!(config.tokens.len(), 2);
    assert_eq!(config.tokens[0].teams, None);
    assert_eq!(
        config.tokens[1].teams,
        Some(vec!["web".to_owned(), "docs".to_owned()])
    );
    assert!(!format!("{config:?}").contains(WRITER));
}

fn aged(path: &Path, age: Duration) {
    fs::File::options()
        .write(true)
        .open(path)
        .expect("opens")
        .set_modified(SystemTime::now() - age)
        .expect("dated");
}

#[test]
fn evicts_old_entries_then_the_least_recently_used() {
    let dir = repo(&[]);
    let folder = Folder::new(dir.path()).expect("the folder exists");
    for (which, days) in [('a', 20), ('b', 3), ('c', 2), ('d', 1)] {
        folder.put("web", &hash(which), &[0; 100]).expect("stored");
        let path = dir
            .path()
            .join("web")
            .join(&hash(which).as_str()[..2])
            .join(format!("{}.axle", hash(which)));
        aged(&path, Duration::from_hours(days * 24));
    }
    let evicted = folder
        .evict(Duration::from_hours(14 * 24), 250)
        .expect("evicts");
    assert_eq!(evicted.entries, 2);
    assert_eq!(evicted.bytes, 200);
    assert_eq!(folder.exists("web", &hash('a')).ok(), Some(false));
    assert_eq!(folder.exists("web", &hash('b')).ok(), Some(false));
    assert_eq!(folder.exists("web", &hash('c')).ok(), Some(true));
    assert_eq!(folder.exists("web", &hash('d')).ok(), Some(true));
}

#[test]
fn evicts_only_cache_entries_from_its_folder() {
    let dir = repo(&[]);
    let folder = Folder::new(dir.path()).expect("the folder exists");
    let web = dir.path().join("web");
    let others = [
        dir.path().join("notes.txt"),
        dir.path().join("download.part"),
        web.join("readme.md"),
        web.join("old.axle"),
        web.join("ab").join("notes.txt"),
    ];
    fs::create_dir_all(web.join("ab")).expect("created");
    for file in &others {
        fs::write(file, [0; 50]).expect("written");
        aged(file, Duration::from_hours(30 * 24));
    }
    let evicted = folder
        .evict(Duration::from_hours(14 * 24), 10)
        .expect("evicts");
    assert_eq!(evicted, Evicted::default());
    for file in &others {
        assert!(file.is_file(), "{} was removed", file.display());
    }
}

#[test]
fn removes_one_entry_and_leaves_the_rest() {
    let dir = repo(&[]);
    let folder = Folder::new(dir.path()).expect("the folder exists");
    for which in ['a', 'b'] {
        folder.put("web", &hash(which), b"entry").expect("stored");
    }
    folder.put("docs", &hash('a'), b"docs").expect("stored");
    folder.remove("web", &hash('a')).expect("removed");
    assert_eq!(folder.exists("web", &hash('a')).ok(), Some(false));
    assert_eq!(folder.exists("web", &hash('b')).ok(), Some(true));
    assert_eq!(folder.exists("docs", &hash('a')).ok(), Some(true));
    assert_eq!(folder.remove("web", &hash('a')).ok(), Some(()));
}

#[test]
fn cleans_a_teams_entries_only_for_a_token_that_may_write() {
    let (storage, running) = server(&[]);
    let writer = Http::new(&running.url(), "web", Some(WRITER.to_owned()), TIMEOUT);
    let reader = Http::new(&running.url(), "web", Some(READER.to_owned()), TIMEOUT);
    let docs = Http::new(&running.url(), "docs", Some(WRITER.to_owned()), TIMEOUT);
    for which in ['a', 'b'] {
        writer.put(&hash(which), b"entry").expect("stored");
    }
    docs.put(&hash('c'), b"docs").expect("stored");
    aged(
        &storage
            .path()
            .join("web")
            .join("aa")
            .join(format!("{}.axle", hash('a'))),
        Duration::from_hours(10 * 24),
    );
    assert_eq!(reader.clean(None), Err(Failure::ReadOnly));
    assert_eq!(
        writer.clean(Some(Duration::from_hours(7 * 24))),
        Ok(Removed {
            entries: 1,
            bytes: 5
        })
    );
    assert_eq!(writer.get(&hash('a')), Ok(None));
    assert_eq!(
        writer.clean(None),
        Ok(Removed {
            entries: 1,
            bytes: 5
        })
    );
    assert_eq!(writer.get(&hash('b')), Ok(None));
    assert_eq!(docs.get(&hash('c')), Ok(Some(b"docs".to_vec())));
}

#[test]
fn stores_entries_in_an_s3_bucket() {
    let fake = axle_test_utils::FakeS3::start();
    let storage = repo(&[]);
    let variables = fake.variables();
    let mut extra: Vec<(&str, &str)> = variables
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    extra.push(("AXLE_SERVER_STORAGE", "s3://cache/shared"));
    let config = config(storage.path(), &extra).expect("a valid config");
    let running = axle_server::spawn(config).expect("the server starts");
    let writer = Http::new(&running.url(), "web", Some(WRITER.to_owned()), TIMEOUT);
    writer.put(&hash('a'), b"entry").expect("stored");
    assert_eq!(writer.get(&hash('a')), Ok(Some(b"entry".to_vec())));
    assert_eq!(
        fake.objects(),
        [format!("/cache/shared/web/{}.axle", hash('a'))]
    );
    assert_eq!(fake.unsigned(), 0);
}

#[test]
fn refuses_a_large_upload_that_gives_no_length() {
    use std::io::{Read, Write};

    let (_storage, running) = server(&[("AXLE_SERVER_MAX_ENTRY", "1KB")]);
    let mut stream = std::net::TcpStream::connect(running.address).expect("connects");
    let chunk = "0".repeat(1_500);
    write!(
        stream,
        "PUT /v1/cache/{} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {WRITER}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{chunk}\r\n0\r\n\r\n",
        hash('7'),
        chunk.len()
    )
    .expect("sends");
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    assert!(answer.starts_with("HTTP/1.1 413"), "{answer}");
}
