use std::fs;
use std::path::Path;

use axle_run::schema;

#[test]
fn ships_an_up_to_date_event_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../npm/axle/events.schema.json");
    let generated = schema();
    if std::env::var_os("AXLE_WRITE_SCHEMA").is_some() {
        let text = serde_json::to_string_pretty(&generated).expect("the schema is JSON");
        fs::write(&path, format!("{text}\n")).expect("the schema is written");
    }
    let committed = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        serde_json::from_str::<serde_json::Value>(&committed).ok() == Some(generated),
        "npm/axle/events.schema.json is out of date; run the axle-run tests with AXLE_WRITE_SCHEMA=1 to update it"
    );
}
