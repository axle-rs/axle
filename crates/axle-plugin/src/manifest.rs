use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::error::Error;

pub(crate) const FILE: &str = "axle-plugin.toml";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    pub name: String,
    pub title: Option<String>,
    pub protocol: u32,
    #[serde(default)]
    pub command: Vec<String>,
    pub generators: Option<String>,
    pub settings: Option<Vec<String>>,
}

impl Manifest {
    pub fn read(plugin: &str, folder: &Path) -> Result<(Self, String), Error> {
        let text = fs::read_to_string(folder.join(FILE)).map_err(|_| Error::NotFound {
            plugin: plugin.to_owned(),
            folder: folder.display().to_string(),
        })?;
        let manifest: Self = toml::from_str(&text).map_err(|error| Error::BadManifest {
            plugin: plugin.to_owned(),
            reason: error.message().to_owned(),
        })?;
        if manifest.command.is_empty() && manifest.generators.is_none() {
            return Err(Error::BadManifest {
                plugin: plugin.to_owned(),
                reason: "it needs a command to run, generators to ship, or both".to_owned(),
            });
        }
        Ok((manifest, text))
    }

    #[must_use]
    pub fn runs(&self) -> bool {
        !self.command.is_empty()
    }
}
