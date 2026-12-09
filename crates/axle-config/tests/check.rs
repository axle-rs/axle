use axle_config::{Error, FileKind, check_text, preset};
use axle_test_utils::repo;

#[test]
fn checks_unsaved_text_the_way_a_run_reads_the_file() {
    let root = repo(&[("axle.toml", "")]);
    let check = |text: &str| check_text(root.path(), "axle.toml", text, FileKind::Root);
    assert_eq!(check("[tasks.build]\noutputs = [\"dist/**\"]\n"), Ok(()));
    assert!(matches!(
        check("\nenv = [\"API_URL\"]\n"),
        Err(Error::Outdated {
            line: 2,
            old: "env",
            ..
        })
    ));
    assert!(matches!(
        check("[tasks.build]\noutputz = []\n"),
        Err(Error::Parse {
            line: 2,
            column: 1,
            ..
        })
    ));
    let output = check("[tasks.build]\noutputs = [\"dist/[\"]\n").expect_err("it's broken");
    assert!(matches!(output, Error::InvalidGlob { line: 2, .. }));
    assert_eq!(output.code(), "invalid-output-pattern");
    let input = check("[tasks.build]\ninputs = [\"src/[\"]\n").expect_err("it's broken");
    assert!(matches!(input, Error::InvalidGlob { line: 2, .. }));
    assert_eq!(input.code(), "invalid-input-pattern");
    assert!(input.hint().contains("src/**"));
    assert!(matches!(
        check("extends = [\"@acme/axle-preset\"]\n"),
        Err(Error::MissingPreset { line: 1, .. })
    ));
}

#[test]
fn checks_a_project_file_against_the_sets_the_root_names() {
    let root = repo(&[("axle.toml", "[inputs]\nsource = [\"src/**\"]\n")]);
    let check = |text: &str, kind| check_text(root.path(), "web/axle.toml", text, kind);
    let uses = "[tasks.build]\ninputs = [\"^source\"]\n";
    assert_eq!(check(uses, FileKind::Package), Ok(()));
    assert!(check("[tasks.build]\ninputs = [\"^sauce\"]\n", FileKind::Package).is_err());
    assert!(check("name = \"api\"\n", FileKind::Package).is_err());
    assert!(check("tags = []\n", FileKind::Project).is_err());
    assert_eq!(check("name = \"api\"\n", FileKind::Other), Ok(()));
}

#[test]
fn finds_a_preset_by_path_or_installed_package() {
    let root = repo(&[
        ("presets/base.toml", ""),
        ("node_modules/@acme/axle-preset/axle.toml", ""),
    ]);
    let file = root.path().join("axle.toml");
    assert_eq!(
        preset(root.path(), &file, "./presets/base.toml"),
        Some(root.path().join("presets").join("base.toml"))
    );
    assert_eq!(
        preset(root.path(), &file, "@acme/axle-preset"),
        Some(
            root.path()
                .join("node_modules/@acme/axle-preset")
                .join("axle.toml")
        )
    );
    assert_eq!(preset(root.path(), &file, "@acme/missing"), None);
}
