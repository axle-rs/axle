use serde::{Deserialize, Serialize};

const OFFICIAL: &str = include_str!("../../../plugins/official.json");
const COMMUNITY: &str = include_str!("../../../plugins/community/plugins.json");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub name: String,
    pub description: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generators: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detects: Vec<String>,
    #[serde(default)]
    pub official: bool,
}

#[derive(Debug, Deserialize)]
struct List {
    plugins: Vec<Listed>,
}

fn read(text: &str, official: bool) -> Vec<Listed> {
    serde_json::from_str::<List>(text)
        .expect("the plugin lists in plugins/ are valid")
        .plugins
        .into_iter()
        .map(|listed| Listed { official, ..listed })
        .collect()
}

#[must_use]
pub fn plugins() -> Vec<Listed> {
    let mut all = read(OFFICIAL, true);
    all.extend(read(COMMUNITY, false));
    all
}
