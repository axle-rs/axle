use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub struct Framework {
    pub name: &'static str,
    pub dependency: &'static str,
    pub env_prefixes: &'static [&'static str],
    pub cache_folders: &'static [&'static str],
}

const fn framework(
    name: &'static str,
    dependency: &'static str,
    env_prefixes: &'static [&'static str],
    cache_folders: &'static [&'static str],
) -> Framework {
    Framework {
        name,
        dependency,
        env_prefixes,
        cache_folders,
    }
}

pub const FRAMEWORKS: [Framework; 15] = [
    framework("Next.js", "next", &["NEXT_PUBLIC_"], &[".next/cache"]),
    framework("Vite", "vite", &["VITE_"], &[]),
    framework("Astro", "astro", &["PUBLIC_"], &[]),
    framework("SvelteKit", "@sveltejs/kit", &["PUBLIC_"], &[]),
    framework("Nuxt", "nuxt", &["NUXT_PUBLIC_"], &[]),
    framework("Gatsby", "gatsby", &["GATSBY_"], &[".cache"]),
    framework("Create React App", "react-scripts", &["REACT_APP_"], &[]),
    framework("Vue CLI", "@vue/cli-service", &["VUE_APP_"], &[]),
    framework("Expo", "expo", &["EXPO_PUBLIC_"], &[]),
    framework("RedwoodJS", "@redwoodjs/core", &["REDWOOD_ENV_"], &[]),
    framework("Sanity", "sanity", &["SANITY_STUDIO_"], &[]),
    framework("SolidStart", "@solidjs/start", &["VITE_"], &[]),
    framework("Qwik", "@builder.io/qwik", &["PUBLIC_"], &[]),
    framework("Hydrogen", "@shopify/hydrogen", &["PUBLIC_"], &[]),
    framework("Storybook", "storybook", &["STORYBOOK_"], &[]),
];

impl Framework {
    fn reads(&self, variable: &str) -> bool {
        self.env_prefixes
            .iter()
            .any(|prefix| variable.starts_with(prefix) && variable.len() > prefix.len())
    }
}

#[must_use]
pub fn detect<'a>(dependencies: impl IntoIterator<Item = &'a str>) -> Vec<&'static Framework> {
    let dependencies: Vec<&str> = dependencies.into_iter().collect();
    FRAMEWORKS
        .iter()
        .filter(|framework| dependencies.contains(&framework.dependency))
        .collect()
}

#[must_use]
pub fn variables(
    frameworks: &[&Framework],
    environment: impl IntoIterator<Item = (String, String)>,
) -> BTreeMap<String, String> {
    environment
        .into_iter()
        .filter(|(name, _)| frameworks.iter().any(|framework| framework.reads(name)))
        .collect()
}

pub fn env_files(frameworks: &[&Framework], folder: &Path) -> io::Result<Vec<String>> {
    if frameworks.is_empty() {
        return Ok(Vec::new());
    }
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if (name == ".env" || name.starts_with(".env.")) && !entry.file_type()?.is_dir() {
            found.push(name);
        }
    }
    found.sort();
    Ok(found)
}
