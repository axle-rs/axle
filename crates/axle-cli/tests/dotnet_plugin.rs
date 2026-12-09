use axle_test_utils::{
    TempDir, axle, git_repo, installed, official_plugin, statuses, stderr, stdout, write,
};
use serde_json::{Value, json};

const LIBRARY: &str = r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net$(NETCoreAppMaximumVersion)</TargetFramework>
  </PropertyGroup>
"#;

fn repository() -> TempDir {
    git_repo(&[
        (".gitignore", "bin/\nobj/\n.axle/\n"),
        (
            "axle.toml",
            &format!(
                "[plugins.dotnet]\nsource = \"{}\"\ntimeout = 300\n",
                official_plugin("dotnet")
                    .display()
                    .to_string()
                    .replace('\\', "/")
            ),
        ),
        (
            "src/Numbers/Numbers.csproj",
            &format!("{LIBRARY}</Project>\n"),
        ),
        (
            "src/Numbers/Answer.cs",
            "namespace Numbers;\n\npublic static class Answer\n{\n    public static int Value => 42;\n}\n",
        ),
        (
            "src/Api/Api.csproj",
            &format!(
                "{LIBRARY}  <ItemGroup>\n    <ProjectReference Include=\"..\\Numbers\\Numbers.csproj\" />\n  </ItemGroup>\n</Project>\n"
            ),
        ),
        (
            "src/Api/Doubled.cs",
            "namespace Api;\n\npublic static class Doubled\n{\n    public static int Value => Numbers.Answer.Value * 2;\n}\n",
        ),
    ])
}

#[test]
fn builds_the_projects_of_a_dotnet_repository_from_the_cache() {
    if !installed("dotnet") {
        return;
    }
    let dir = repository();
    let cache = dir.path().join(".axle/cache");
    let settings = [
        ("AXLE_CACHE", "local:rw"),
        ("AXLE_CACHE_DIR", cache.to_str().unwrap_or_default()),
        ("DOTNET_CLI_TELEMETRY_OPTOUT", "1"),
        ("DOTNET_NOLOGO", "1"),
    ];
    let listed = axle!(dir.path(), &["list", "--json"], &settings);
    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    let listed: Value = serde_json::from_str(&stdout(&listed)).expect("JSON");
    let api = listed["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .find(|package| package["name"] == "Api")
        .expect("the project is listed");
    assert_eq!(
        (&api["path"], &api["kind"], &api["dependencies"]),
        (&json!("src/Api"), &json!("plugin"), &json!(["Numbers"]))
    );
    let all = |status: &str| {
        ["Numbers#build", "Api#build"]
            .map(|task| (task.to_owned(), status.to_owned()))
            .to_vec()
    };
    let run = |dir: &TempDir| {
        let output = axle!(dir.path(), &["run", "build", "--json"], &settings);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        statuses(&output)
    };
    assert_eq!(run(&dir), all("passed"));
    assert_eq!(run(&dir), all("cached"));
    write(
        dir.path(),
        &[(
            "src/Numbers/Answer.cs",
            "namespace Numbers;\n\npublic static class Answer\n{\n    public static int Value => 41 + 1;\n}\n",
        )],
    );
    assert_eq!(run(&dir), all("passed"));
}
