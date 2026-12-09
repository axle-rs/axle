use axle_migrate::{Migrated, plugins, settings, with_plugin_settings};
use serde_json::{Map, Value, json};

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        _ => panic!("an object"),
    }
}

#[test]
fn renames_the_root_keys_where_they_were() {
    let before = "# Settings\nframeworkEnv = false\nenv = [\"A\"] # read by builds\npassThroughEnv = [\"B\"]\n\n[tasks.build]\nenv = [\"C\"]\n";
    assert_eq!(
        settings(before),
        Ok(Migrated {
            text: "# Settings\nframeworkEnv = false\nglobalEnv = [\"A\"] # read by builds\nglobalPassThroughEnv = [\"B\"]\n\n[tasks.build]\nenv = [\"C\"]\n".to_owned(),
            changes: vec![
                "env at the root is now globalEnv".to_owned(),
                "passThroughEnv at the root is now globalPassThroughEnv".to_owned(),
            ],
        })
    );
    let after = settings(before).expect("migrated").text;
    assert_eq!(
        settings(&after),
        Ok(Migrated {
            text: after.clone(),
            changes: Vec::new(),
        })
    );
    assert!(settings("env = [").is_err());
}

#[test]
fn reads_and_rewrites_a_plugins_settings() {
    let text = "[plugins.python]\nsource = \"./tools/python\"\ntimeout = 60\n# The version\npython = \"3.13\"\nuv = true\n";
    let found = plugins(text).expect("the plugins");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "python");
    assert_eq!(found[0].source, "./tools/python");
    assert_eq!(found[0].timeout, Some(60));
    assert_eq!(
        Value::Object(found[0].settings.clone()),
        json!({ "python": "3.13", "uv": true })
    );

    let settings = object(
        json!({ "extras": ["dev"], "paths": { "src": "src" }, "uv": true, "version": "3.13" }),
    );
    assert_eq!(
        with_plugin_settings(text, &found[0], &settings),
        Ok("[plugins.python]\nsource = \"./tools/python\"\ntimeout = 60\nuv = true\nextras = [\"dev\"]\npaths = { src = \"src\" }\nversion = \"3.13\"\n".to_owned())
    );
    assert_eq!(
        with_plugin_settings(text, &found[0], &object(json!({ "uv": null }))),
        Err("TOML has no null".to_owned())
    );
    assert_eq!(
        with_plugin_settings(text, &found[0], &object(json!({ "source": "elsewhere" }))),
        Err("the plugin's settings can't have source, which Axle keeps for itself".to_owned())
    );
    assert_eq!(
        plugins("[plugins.x]\nuv = true\n"),
        Err("plugins.x needs a source".to_owned())
    );
}
