use std::fs;
use std::path::Path;

use axle_engine::catalog;

#[test]
fn lists_the_generators_each_official_plugin_ships() {
    let plugins = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    for plugin in catalog::plugins()
        .into_iter()
        .filter(|plugin| plugin.official)
    {
        let repository = plugin.repository.as_deref().unwrap_or_default();
        let (_, folder) = repository
            .split_once("/plugins/")
            .expect("an official plugin's repository is a folder in plugins/");
        let generators = plugins.join(folder).join("generators");
        let mut found: Vec<String> = fs::read_dir(&generators).map_or_default(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().join("generator.toml").is_file())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        });
        found.sort();
        assert_eq!(
            plugin.generators, found,
            "plugins/official.json lists other generators for {} than plugins/{folder}/generators has",
            plugin.name
        );
    }
}

#[test]
fn detects_a_tool_only_when_a_package_uses_it_directly() {
    let dir = axle_test_utils::repo(&[
        (
            "packages/ui/package.json",
            r#"{ "devDependencies": { "esbuild": "^0.28.0", "rollup": "^4.0.0", "rollup-plugin-esbuild": "^6.0.0" } }"#,
        ),
        (
            "packages/tools/package.json",
            r#"{ "devDependencies": { "esbuild": "^0.28.0" } }"#,
        ),
    ]);
    let folders = |folder: &str| vec![folder.to_owned()];
    assert_eq!(
        axle_engine::finish::detected(dir.path(), &folders("packages/ui"), &[]),
        ["rollup"]
    );
    assert_eq!(
        axle_engine::finish::detected(dir.path(), &folders("packages/tools"), &[]),
        ["esbuild"]
    );
}
