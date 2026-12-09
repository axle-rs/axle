use std::io::Read as _;
use std::path::{Path, PathBuf};

use axle_plugin::{Error, Remote, Source, Store, download, locate, sha256};
use axle_test_utils::{Server, TempDir, plugin, repo, tarball};

fn store(dir: &TempDir, server: &Server) -> Store {
    Store {
        folder: dir.path().join("plugins"),
        registry: server.url.clone(),
    }
}

fn served() -> (Server, String) {
    let archive = tarball(&plugin("services"), "services-1.0.0");
    let hash = sha256(&archive);
    (
        Server::start(vec![("/services.tar.gz".to_owned(), archive)]),
        hash,
    )
}

#[test]
fn reads_each_kind_of_source() {
    assert_eq!(
        Source::parse("./tools/reports"),
        Source::Folder("./tools/reports".to_owned())
    );
    assert_eq!(
        Source::parse("npm:@axle-rs/plugin-python@0.1.0"),
        Source::Remote(Remote::Npm {
            name: "@axle-rs/plugin-python".to_owned(),
            version: "0.1.0".to_owned()
        })
    );
    assert_eq!(
        Source::parse("npm:axle-plugin-go"),
        Source::Remote(Remote::Npm {
            name: "axle-plugin-go".to_owned(),
            version: String::new()
        })
    );
    let url = "https://example.com/reports.tar.gz";
    assert_eq!(
        Source::parse(url),
        Source::Remote(Remote::Url(url.to_owned()))
    );
    assert_eq!(Source::parse(url).to_string(), url);
}

#[test]
fn downloads_a_plugin_once_and_checks_its_hash() {
    let (server, hash) = served();
    let dir = repo(&[]);
    let store = store(&dir, &server);
    let source = Source::parse(&format!("{}/services.tar.gz", server.url));
    let folder = locate("services", &source, Some(&hash), dir.path(), Some(&store))
        .expect("the plugin is downloaded");
    assert!(folder.join("axle-plugin.toml").is_file());
    assert!(folder.join("index.mjs").is_file());
    let again = locate("services", &source, Some(&hash), dir.path(), Some(&store))
        .expect("the plugin is found");
    assert_eq!(again, folder);
    assert_eq!(server.hits("/services.tar.gz"), 1);
}

#[test]
fn refuses_a_download_without_the_right_hash() {
    let (server, hash) = served();
    let dir = repo(&[]);
    let store = store(&dir, &server);
    let source = Source::parse(&format!("{}/services.tar.gz", server.url));
    let wrong = format!("sha256-{}", "0".repeat(64));
    let error = locate("services", &source, Some(&wrong), dir.path(), Some(&store))
        .expect_err("the hash differs");
    assert_eq!(error.code(), "plugin-hash-mismatch");
    assert!(error.to_string().contains(&hash), "{error}");
    assert!(!Path::new(&store.folder).join(&wrong[7..]).exists());
    let missing =
        locate("services", &source, None, dir.path(), Some(&store)).expect_err("there is no hash");
    assert_eq!(missing.code(), "plugin-needs-a-hash");
    let escaping = locate(
        "services",
        &source,
        Some("sha256-../../elsewhere"),
        dir.path(),
        Some(&store),
    )
    .expect_err("the hash is no hash");
    assert_eq!(escaping.code(), "plugin-needs-a-hash");
    let absent = Source::parse(&format!("{}/absent.tar.gz", server.url));
    let error = locate("services", &absent, Some(&hash), dir.path(), Some(&store))
        .expect_err("nothing is served there");
    assert_eq!(error.code(), "plugin-download-failed");
}

#[test]
fn finds_the_latest_version_of_an_npm_package() {
    let archive = tarball(&plugin("services"), "package");
    let hash = sha256(&archive);
    let server = Server::start(vec![("/tarball.tgz".to_owned(), archive)]);
    let document = format!(
        r#"{{ "version": "1.2.0", "dist": {{ "tarball": "{}/tarball.tgz" }} }}"#,
        server.url
    );
    server.add("/@acme%2fservices/latest", document.into_bytes());
    let dir = repo(&[]);
    let downloaded = download(
        "services",
        &Remote::Npm {
            name: "@acme/services".to_owned(),
            version: String::new(),
        },
        &store(&dir, &server),
    )
    .expect("the package is downloaded");
    assert_eq!(downloaded.source.to_string(), "npm:@acme/services@1.2.0");
    assert_eq!(downloaded.hash, hash);
    assert!(downloaded.folder.join("axle-plugin.toml").is_file());
}

type Builder = tar::Builder<flate2::write::GzEncoder<Vec<u8>>>;

const MANIFEST: &str = "name = \"packed\"\n";

fn header(name: &str, size: u64, mode: u32) -> tar::Header {
    let mut header = tar::Header::new_old();
    header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
    header.set_size(size);
    header.set_mode(mode);
    header.set_cksum();
    header
}

fn add(builder: &mut Builder, name: &str, content: &str, mode: u32) {
    builder
        .append(
            &header(name, content.len() as u64, mode),
            content.as_bytes(),
        )
        .expect("the entry is added");
}

fn located(build: impl FnOnce(&mut Builder)) -> (TempDir, Result<PathBuf, Error>) {
    let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::fast(),
    ));
    add(&mut builder, "package/axle-plugin.toml", MANIFEST, 0o644);
    build(&mut builder);
    let archive = builder
        .into_inner()
        .and_then(flate2::write::GzEncoder::finish)
        .expect("the archive is finished");
    let hash = sha256(&archive);
    let server = Server::start(vec![("/packed.tar.gz".to_owned(), archive)]);
    let dir = repo(&[]);
    let source = Source::parse(&format!("{}/packed.tar.gz", server.url));
    let found = locate(
        "packed",
        &source,
        Some(&hash),
        dir.path(),
        Some(&store(&dir, &server)),
    );
    (dir, found)
}

fn refused(build: impl FnOnce(&mut Builder), says: &str) -> TempDir {
    let (dir, found) = located(build);
    let error = found.expect_err("the archive is refused");
    assert_eq!(error.code(), "plugin-could-not-be-unpacked");
    assert!(error.to_string().contains(says), "{error}");
    let left: Vec<_> = std::fs::read_dir(dir.path().join("plugins"))
        .map_or_default(|entries| entries.flatten().map(|entry| entry.file_name()).collect());
    assert!(left.is_empty(), "{left:?}");
    dir
}

#[test]
fn leaves_nothing_behind_when_an_archive_points_outside_its_folder() {
    let dir = refused(
        |builder| add(builder, "package/../../evil.txt", "evil\n", 0o644),
        "points outside",
    );
    assert!(!dir.path().join("evil.txt").exists());
}

#[test]
fn refuses_an_archive_whose_extended_header_hides_how_much_it_unpacks_to() {
    const HIDDEN: u64 = 1024 * 1024 * 1024 + 1;
    refused(
        |builder| {
            builder
                .append_pax_extensions([("size", HIDDEN.to_string().as_bytes())])
                .expect("the extended header is added");
            builder
                .append(
                    &header("package/zeros.bin", 0, 0o644),
                    std::io::repeat(0).take(HIDDEN),
                )
                .expect("the entry is added");
        },
        "more than Axle takes",
    );
}

#[cfg(unix)]
#[test]
fn keeps_a_program_in_a_plugin_executable() {
    use std::os::unix::fs::PermissionsExt;

    let (_dir, found) = located(|builder| add(builder, "package/bin/native", "#!/bin/sh\n", 0o755));
    let folder = found.expect("the plugin is unpacked");
    let mode = |file: &str| {
        std::fs::metadata(folder.join(file))
            .expect("the file is unpacked")
            .permissions()
            .mode()
    };
    assert_ne!(mode("bin/native") & 0o111, 0);
    assert_eq!(mode("axle-plugin.toml") & 0o111, 0);
}

#[test]
fn downloads_from_another_computer_only_over_https() {
    let dir = repo(&[]);
    let (server, _) = served();
    let store = store(&dir, &server);
    let source = Remote::Url("http://plugins.invalid/services.tar.gz".to_owned());
    let error = download("services", &source, &store).expect_err("the address isn't https");
    assert_eq!(error.code(), "plugin-download-failed");
    assert!(error.to_string().contains("https"), "{error}");
}
