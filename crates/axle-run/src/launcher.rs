use std::fmt;
use std::path::PathBuf;
use std::process::Command;

use axle_repository::PackageManager;

#[derive(Debug, Clone)]
pub struct Launcher {
    pub program: PathBuf,
    pub before_script: Vec<String>,
    pub separator: bool,
}

#[derive(Debug)]
pub struct MissingPackageManager(pub PackageManager);

impl fmt::Display for MissingPackageManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "this repository uses {}, which isn't installed", self.0)
    }
}

impl std::error::Error for MissingPackageManager {}

impl MissingPackageManager {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        "package-manager-missing"
    }

    #[must_use]
    pub fn hint(&self) -> String {
        let url = match self.0 {
            PackageManager::Npm => "https://nodejs.org",
            PackageManager::Pnpm => "https://pnpm.io/installation",
            PackageManager::Yarn => "https://yarnpkg.com/getting-started/install",
            PackageManager::Bun => "https://bun.sh",
            PackageManager::Nub => "https://nubjs.com",
            PackageManager::Aube => "https://aube.sh/installation",
        };
        format!("Install {} from {url}, then run axle again.", self.0)
    }
}

impl Launcher {
    #[must_use]
    pub fn named(manager: PackageManager) -> Self {
        Self {
            program: manager.program().into(),
            before_script: vec!["run".to_owned()],
            separator: manager == PackageManager::Npm,
        }
    }

    pub fn find(manager: PackageManager) -> Result<Self, MissingPackageManager> {
        let named = Self::named(manager);
        which::which(&named.program)
            .map(|program| Self { program, ..named })
            .map_err(|_| MissingPackageManager(manager))
    }

    #[must_use]
    pub fn arguments(&self, script: &str, extra: &[String]) -> Vec<String> {
        let mut arguments = self.before_script.clone();
        arguments.push(script.to_owned());
        if !extra.is_empty() && self.separator {
            arguments.push("--".to_owned());
        }
        arguments.extend_from_slice(extra);
        arguments
    }
}

#[cfg(unix)]
#[must_use]
pub fn shell(line: &str, arguments: &[String]) -> Command {
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg(format!("{line} \"$@\""))
        .arg("sh")
        .args(arguments);
    command
}

#[cfg(windows)]
#[must_use]
pub fn shell(line: &str, arguments: &[String]) -> Command {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new(std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into()));
    command.raw_arg(format!(
        "/e:on /v:off /d /s /c \"{}\"",
        command_line(line, arguments)
    ));
    command
}

#[cfg(windows)]
pub(crate) const LITERAL_PERCENT: &str = "%cd:~,%";

#[cfg(windows)]
pub(crate) fn command_line(line: &str, arguments: &[String]) -> String {
    let mut text = line.to_owned();
    for argument in arguments {
        text.push(' ');
        quoted(&mut text, argument);
    }
    text
}

#[cfg(windows)]
fn quoted(text: &mut String, argument: &str) {
    let special = [
        ' ', '\t', '"', '&', '|', '<', '>', '^', '%', '!', '(', ')', ',', ';', '=',
    ];
    if !argument.is_empty() && !argument.contains(special) {
        text.push_str(argument);
        return;
    }
    text.push('"');
    let mut backslashes = 0;
    for character in argument.chars() {
        match character {
            '\\' => backslashes += 1,
            '"' => {
                text.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
            }
            _ => backslashes = 0,
        }
        match character {
            '"' => text.push_str("\"\""),
            '%' => {
                text.push('%');
                text.push_str(LITERAL_PERCENT);
            }
            '\r' | '\n' => text.push(' '),
            _ => text.push(character),
        }
    }
    text.extend(std::iter::repeat_n('\\', backslashes));
    text.push('"');
}

#[cfg(test)]
mod tests {
    use super::Launcher;

    fn arguments(separator: bool, extra: &[&str]) -> Vec<String> {
        let launcher = Launcher {
            program: "pm".into(),
            before_script: vec!["run".to_owned()],
            separator,
        };
        let extra: Vec<String> = extra.iter().map(|&text| text.to_owned()).collect();
        launcher.arguments("test", &extra)
    }

    #[test]
    fn adds_a_separator_only_where_the_package_manager_needs_one() {
        assert_eq!(arguments(false, &["--watch"]), ["run", "test", "--watch"]);
        assert_eq!(
            arguments(true, &["--watch"]),
            ["run", "test", "--", "--watch"]
        );
        assert_eq!(arguments(true, &[]), ["run", "test"]);
    }
}
