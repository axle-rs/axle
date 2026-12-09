use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT: &str = "https://registry.npmjs.org";
const TOKEN: &str = ":_authToken";

pub(crate) struct Npmrc {
    entries: Vec<(String, String)>,
}

impl Npmrc {
    pub(crate) fn read(root: &Path, folder: &str) -> Self {
        let mut files = vec![root.join(folder).join(".npmrc")];
        if !folder.is_empty() {
            files.push(root.join(".npmrc"));
        }
        files.extend(user());
        let entries = files
            .iter()
            .filter_map(|file| fs::read_to_string(file).ok())
            .flat_map(|text| parsed(&text))
            .collect();
        Self { entries }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(found, _)| found == key)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn registry(&self, name: &str, configured: Option<&str>) -> String {
        let scoped = name
            .strip_prefix('@')
            .and_then(|rest| rest.split_once('/'))
            .and_then(|(scope, _)| self.get(&format!("@{scope}:registry")));
        let variable = env::var("npm_config_registry")
            .or_else(|_| env::var("NPM_CONFIG_REGISTRY"))
            .ok();
        configured
            .or(scoped)
            .or(variable.as_deref())
            .or_else(|| self.get("registry"))
            .unwrap_or(DEFAULT)
            .trim_end_matches('/')
            .to_owned()
    }

    pub(crate) fn token(&self, registry: &str) -> Option<&str> {
        let place = registry
            .split_once("://")
            .map_or(registry, |(_, rest)| rest)
            .trim_end_matches('/');
        let place = format!("//{place}/");
        self.entries
            .iter()
            .filter_map(|(key, value)| {
                let prefix = key.strip_suffix(TOKEN)?.trim_end_matches('/');
                if prefix.strip_prefix("//").is_none_or(str::is_empty) {
                    return None;
                }
                let prefix = format!("{prefix}/");
                place
                    .starts_with(&prefix)
                    .then_some((prefix.len(), value.as_str()))
            })
            .max_by_key(|(length, _)| *length)
            .map(|(_, value)| value)
            .filter(|value| !value.is_empty())
    }
}

fn user() -> Option<PathBuf> {
    env::var_os("NPM_CONFIG_USERCONFIG")
        .or_else(|| env::var_os("npm_config_userconfig"))
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .or_else(|| env::var_os("USERPROFILE"))
                .map(|home| PathBuf::from(home).join(".npmrc"))
        })
}

fn parsed(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(['#', ';']))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| {
            let value = value.trim().trim_matches(['"', '\'']);
            (key.trim().to_owned(), expanded(value))
        })
        .collect()
}

fn expanded(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        result.push_str(&rest[..start]);
        let name = rest[start + 2..start + end].trim_end_matches('?');
        result.push_str(&env::var(name).unwrap_or_default());
        rest = &rest[start + end + 1..];
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::{Npmrc, parsed};

    fn npmrc(text: &str) -> Npmrc {
        Npmrc {
            entries: parsed(text),
        }
    }

    #[test]
    fn sends_a_token_only_to_its_own_registry() {
        let found = npmrc(
            "//registry.npmjs.org/:_authToken=public\n//npm.acme.dev/private/:_authToken=private\n",
        );
        assert_eq!(found.token("https://registry.npmjs.org"), Some("public"));
        assert_eq!(found.token("https://npm.acme.dev/private"), Some("private"));
        assert_eq!(found.token("https://registry.npmjs.org.evil.dev"), None);
        assert_eq!(found.token("https://npm.acme.dev"), None);
    }

    #[test]
    fn never_sends_a_token_tied_to_no_registry() {
        let found = npmrc(":_authToken=everywhere\n/:_authToken=everywhere\n");
        assert_eq!(found.token("https://registry.npmjs.org"), None);
    }
}
