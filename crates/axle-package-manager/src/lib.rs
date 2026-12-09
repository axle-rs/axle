use std::fmt;
use std::path::Path;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageManager {
    Npm,
    Pnpm,
    Yarn,
    Bun,
    Nub,
    Aube,
}

#[derive(Debug, PartialEq, Eq)]
pub struct IgnoredLockfiles {
    pub used: &'static str,
    pub ignored: Vec<&'static str>,
}

const ALL: [PackageManager; 6] = [
    PackageManager::Npm,
    PackageManager::Pnpm,
    PackageManager::Yarn,
    PackageManager::Bun,
    PackageManager::Nub,
    PackageManager::Aube,
];

const FOUND_BY: [(&str, PackageManager); 7] = [
    ("aube-lock.yaml", PackageManager::Aube),
    ("nub.lock", PackageManager::Nub),
    ("pnpm-lock.yaml", PackageManager::Pnpm),
    ("bun.lock", PackageManager::Bun),
    ("bun.lockb", PackageManager::Bun),
    ("yarn.lock", PackageManager::Yarn),
    ("package-lock.json", PackageManager::Npm),
];

impl PackageManager {
    fn from_field(field: &str) -> Option<Self> {
        let name = field.split_once('@').map_or(field, |(name, _)| name);
        ALL.into_iter().find(|manager| manager.program() == name)
    }

    #[must_use]
    pub const fn lockfiles(self) -> &'static [&'static str] {
        match self {
            Self::Pnpm => &["pnpm-lock.yaml"],
            Self::Npm => &["package-lock.json"],
            Self::Yarn => &["yarn.lock"],
            Self::Bun => &["bun.lock", "bun.lockb"],
            Self::Nub => &[
                "nub.lock",
                "pnpm-lock.yaml",
                "bun.lock",
                "package-lock.json",
                "yarn.lock",
            ],
            Self::Aube => &[
                "aube-lock.yaml",
                "pnpm-lock.yaml",
                "bun.lock",
                "package-lock.json",
                "yarn.lock",
            ],
        }
    }

    #[must_use]
    pub const fn program(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
            Self::Nub => "nub",
            Self::Aube => "aube",
        }
    }

    #[must_use]
    pub fn detect(
        root: &Path,
        declared: &[&str],
        fallback: Self,
    ) -> (Self, Option<IgnoredLockfiles>) {
        if let Some(manager) = declared.iter().find_map(|name| Self::from_field(name)) {
            return (manager, None);
        }
        let found: Vec<(&'static str, Self)> = FOUND_BY
            .into_iter()
            .filter(|(file, _)| root.join(file).is_file())
            .collect();
        let Some((&(used, manager), rest)) = found.split_first() else {
            return (fallback, None);
        };
        let ignored = (!rest.is_empty()).then(|| IgnoredLockfiles {
            used,
            ignored: rest.iter().map(|(file, _)| *file).collect(),
        });
        (manager, ignored)
    }
}

impl fmt::Display for PackageManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
            Self::Yarn => "Yarn",
            Self::Bun => "Bun",
            Self::Nub => "nub",
            Self::Aube => "aube",
        })
    }
}

impl fmt::Display for IgnoredLockfiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "this monorepo has more than one lockfile, so Axle went by {} and ignored {}",
            self.used,
            self.ignored.join(" and ")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::PackageManager;

    #[test]
    fn reads_the_name_before_the_version() {
        assert_eq!(
            PackageManager::from_field("yarn@4.19.0"),
            Some(PackageManager::Yarn)
        );
        assert_eq!(
            PackageManager::from_field("pnpm"),
            Some(PackageManager::Pnpm)
        );
    }

    #[test]
    fn ignores_package_managers_it_does_not_know() {
        assert_eq!(PackageManager::from_field("deno@2.0.0"), None);
    }
}
