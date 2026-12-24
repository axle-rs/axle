use serde_json::Value;

pub(crate) const FOLDER: &str = ".axle";
const LOGO: &str = include_str!("../../../website/src/assets/logo.svg");
const TOKENS: &str = include_str!("../../../website/src/styles/tokens.css");

pub(crate) struct Page {
    pub(crate) html: &'static str,
    pub(crate) style: &'static str,
    pub(crate) logic: &'static str,
    pub(crate) app: &'static str,
}

impl Page {
    pub(crate) fn with(&self, data: &Value) -> String {
        let data = data
            .to_string()
            .replace('<', "\\u003c")
            .replace('>', "\\u003e")
            .replace('&', "\\u0026");
        let script: String = self
            .logic
            .lines()
            .map(|line| line.strip_prefix("export ").unwrap_or(line))
            .chain(
                self.app
                    .lines()
                    .scan(false, |importing, line| {
                        if line.starts_with("import ") {
                            *importing = true;
                        }
                        let skipped = *importing;
                        if skipped && line.contains(" from ") {
                            *importing = false;
                        }
                        Some((!skipped).then_some(line))
                    })
                    .flatten(),
            )
            .collect::<Vec<_>>()
            .join("\n");
        self.html
            .replace("<!-- LOGO -->", LOGO.trim_end())
            .replace("/* STYLE */", &format!("{TOKENS}\n{}", self.style))
            .replace("/* SCRIPT */", &script)
            .replace("/* DATA */", &data)
    }
}
