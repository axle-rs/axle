use std::borrow::Cow;
use std::fmt;
use std::num::NonZeroUsize;
use std::time::Duration;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Concurrency {
    Count(NonZeroUsize),
    Share(NonZeroUsize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Age(pub Duration);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timeout(pub Duration);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Size(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Access {
    pub read: bool,
    pub write: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheMode {
    pub local: Access,
    pub remote: Access,
}

const ACCESS: [(&str, Access); 4] = [
    ("rw", Access::ALL),
    (
        "r",
        Access {
            read: true,
            write: false,
        },
    ),
    (
        "w",
        Access {
            read: false,
            write: true,
        },
    ),
    ("off", Access::NONE),
];

const SIZE_UNITS: [(&str, u64); 4] = [
    ("TB", 1_000_000_000_000),
    ("GB", 1_000_000_000),
    ("MB", 1_000_000),
    ("KB", 1000),
];

impl Concurrency {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.strip_suffix('%') {
            Some(share) => share.parse().ok().map(Self::Share),
            None => text.parse().ok().map(Self::Count),
        }
    }

    #[must_use]
    pub fn tasks(self, cores: NonZeroUsize) -> NonZeroUsize {
        match self {
            Self::Count(count) => count,
            Self::Share(share) => NonZeroUsize::new(cores.get().saturating_mul(share.get()) / 100)
                .unwrap_or(NonZeroUsize::MIN),
        }
    }
}

const AGE_UNITS: [(&str, u64); 2] = [("d", 86_400), ("h", 3600)];

const TIMEOUT_UNITS: [(&str, u64); 3] = [("h", 3600), ("m", 60), ("s", 1)];

fn duration(text: &str, units: &[(&str, u64)]) -> Option<Duration> {
    units.iter().find_map(|(unit, seconds)| {
        let number: u64 = text.strip_suffix(unit)?.parse().ok()?;
        number.checked_mul(*seconds).map(Duration::from_secs)
    })
}

fn show_duration(
    f: &mut fmt::Formatter<'_>,
    duration: Duration,
    units: &[(&str, u64)],
) -> fmt::Result {
    let seconds = duration.as_secs();
    match units.iter().find(|(_, size)| seconds.is_multiple_of(*size)) {
        Some((unit, size)) => write!(f, "{}{unit}", seconds / size),
        None => write!(f, "{seconds}s"),
    }
}

impl Age {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        duration(text, &AGE_UNITS).map(Self)
    }
}

impl Timeout {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        duration(text, &TIMEOUT_UNITS)
            .filter(|duration| !duration.is_zero())
            .map(Self)
    }
}

impl Size {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        SIZE_UNITS.iter().find_map(|(unit, bytes)| {
            let number: u64 = text.strip_suffix(unit)?.trim_end().parse().ok()?;
            Some(Self(number.saturating_mul(*bytes)))
        })
    }
}

impl Access {
    pub const ALL: Self = Self {
        read: true,
        write: true,
    };
    pub const NONE: Self = Self {
        read: false,
        write: false,
    };

    fn parse(text: &str) -> Option<Self> {
        ACCESS
            .iter()
            .find(|(name, _)| *name == text)
            .map(|(_, access)| *access)
    }
}

impl CacheMode {
    pub const DEFAULT: Self = Self {
        local: Access::ALL,
        remote: Access::ALL,
    };
    pub const NONE: Self = Self {
        local: Access::NONE,
        remote: Access::NONE,
    };

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if text == "none" {
            return Some(Self::NONE);
        }
        let mut mode = Self::DEFAULT;
        let (mut local, mut remote) = (false, false);
        for part in text.split(',') {
            let (place, access) = part.split_once(':')?;
            let access = Access::parse(access)?;
            match place {
                "local" if !local => (mode.local, local) = (access, true),
                "remote" if !remote => (mode.remote, remote) = (access, true),
                _ => return None,
            }
        }
        Some(mode)
    }
}

impl fmt::Display for Access {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match (self.read, self.write) {
            (true, true) => "rw",
            (true, false) => "r",
            (false, true) => "w",
            (false, false) => "off",
        })
    }
}

impl fmt::Display for CacheMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == Self::NONE {
            return f.write_str("none");
        }
        write!(f, "local:{},remote:{}", self.local, self.remote)
    }
}

impl fmt::Display for Concurrency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Count(count) => write!(f, "{count}"),
            Self::Share(share) => write!(f, "{share}%"),
        }
    }
}

impl fmt::Display for Age {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        show_duration(f, self.0, &AGE_UNITS)
    }
}

impl fmt::Display for Timeout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        show_duration(f, self.0, &TIMEOUT_UNITS)
    }
}

impl fmt::Display for Size {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match SIZE_UNITS
            .iter()
            .find(|(_, bytes)| self.0.is_multiple_of(*bytes) && self.0 > 0)
        {
            Some((unit, bytes)) => write!(f, "{}{unit}", self.0 / bytes),
            None => write!(f, "{} bytes", self.0),
        }
    }
}

struct Text<T> {
    expected: &'static str,
    parse: fn(&str) -> Option<T>,
    count: Option<fn(u64) -> Option<T>>,
}

impl<T> Visitor<'_> for Text<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.expected)
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<T, E> {
        (self.parse)(text).ok_or_else(|| E::invalid_value(de::Unexpected::Str(text), &self))
    }

    fn visit_i64<E: de::Error>(self, number: i64) -> Result<T, E> {
        let count = u64::try_from(number)
            .ok()
            .and_then(|number| self.count?(number));
        count.ok_or_else(|| E::invalid_value(de::Unexpected::Signed(number), &self))
    }
}

impl<'de> Deserialize<'de> for Concurrency {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Text {
            expected: "a number such as 4, or a share such as \"50%\"",
            parse: Self::parse,
            count: Some(|number| NonZeroUsize::new(usize::try_from(number).ok()?).map(Self::Count)),
        })
    }
}

impl<'de> Deserialize<'de> for Age {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Text {
            expected: "a number of days or hours, such as \"14d\" or \"12h\"",
            parse: Self::parse,
            count: None,
        })
    }
}

impl<'de> Deserialize<'de> for Timeout {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Text {
            expected: "a number of seconds, minutes or hours above zero, such as \"30s\", \"2m\" or \"1h\"",
            parse: Self::parse,
            count: None,
        })
    }
}

impl<'de> Deserialize<'de> for CacheMode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Text {
            expected: "\"none\", or local and remote access such as \"local:rw,remote:r\"",
            parse: Self::parse,
            count: None,
        })
    }
}

impl<'de> Deserialize<'de> for Size {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Text {
            expected: "a size such as \"500MB\" or \"10GB\"",
            parse: Self::parse,
            count: None,
        })
    }
}

macro_rules! shown {
    ($($kind:ty),*) => {$(
        impl Serialize for $kind {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }
    )*};
}

shown!(Concurrency, Age, Timeout, Size, CacheMode);

impl JsonSchema for Concurrency {
    fn schema_name() -> Cow<'static, str> {
        "Concurrency".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "oneOf": [
                { "type": "integer", "minimum": 1 },
                { "type": "string", "pattern": "^[1-9][0-9]*%$" }
            ]
        })
    }
}

impl JsonSchema for Age {
    fn schema_name() -> Cow<'static, str> {
        "Age".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "string", "pattern": "^[0-9]+[dh]$" })
    }
}

impl JsonSchema for Timeout {
    fn schema_name() -> Cow<'static, str> {
        "Timeout".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "string", "pattern": "^0*[1-9][0-9]*[hms]$" })
    }
}

impl JsonSchema for CacheMode {
    fn schema_name() -> Cow<'static, str> {
        "CacheMode".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": "^(none|local:(rw|r|w|off)(,remote:(rw|r|w|off))?|remote:(rw|r|w|off)(,local:(rw|r|w|off))?)$"
        })
    }
}

impl JsonSchema for Size {
    fn schema_name() -> Cow<'static, str> {
        "Size".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "string", "pattern": "^[0-9]+ ?(KB|MB|GB|TB)$" })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Input {
    Glob(String),
    Command(String),
}

#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "a glob, the name of a set, or a command such as { command = \"node --version\" }"
)]
enum WrittenInput {
    Glob(String),
    Command(CommandInput),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandInput {
    command: String,
}

impl fmt::Display for Input {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Glob(glob) => f.write_str(glob),
            Self::Command(command) => write!(f, "{{ command = \"{command}\" }}"),
        }
    }
}

impl<'de> Deserialize<'de> for Input {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match WrittenInput::deserialize(deserializer)? {
            WrittenInput::Glob(glob) => Self::Glob(glob),
            WrittenInput::Command(CommandInput { command }) => Self::Command(command),
        })
    }
}

impl Serialize for Input {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Glob(glob) => serializer.serialize_str(glob),
            Self::Command(command) => CommandInput {
                command: command.clone(),
            }
            .serialize(serializer),
        }
    }
}

impl JsonSchema for Input {
    fn schema_name() -> Cow<'static, str> {
        "Input".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "anyOf": [
                { "type": "string" },
                {
                    "type": "object",
                    "properties": {
                        "command": {
                            "type": "string",
                            "description": "A command whose output is an input, such as node --version. It runs once per run, through the system's shell, at the repository root."
                        }
                    },
                    "required": ["command"],
                    "additionalProperties": false
                }
            ]
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upstream {
    pub host: String,
    pub port: u16,
}

impl Upstream {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let address = text.strip_prefix("http://")?.trim_end_matches('/');
        let (host, port) = address.rsplit_once(':')?;
        let port: u16 = port.parse().ok().filter(|port| *port > 0)?;
        let plain = !host.is_empty()
            && host
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || ".-[]:".contains(character));
        plain.then(|| Self {
            host: host.to_owned(),
            port,
        })
    }
}

impl fmt::Display for Upstream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.host, self.port)
    }
}

impl<'de> Deserialize<'de> for Upstream {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Text {
            expected: "the port of a dev server on this machine, such as 5173, or its address, such as \"http://localhost:5173\"",
            parse: Self::parse,
            count: Some(|number| {
                u16::try_from(number)
                    .ok()
                    .filter(|port| *port > 0)
                    .map(|port| Self {
                        host: "localhost".to_owned(),
                        port,
                    })
            }),
        })
    }
}

impl Serialize for Upstream {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("http://{self}"))
    }
}

impl JsonSchema for Upstream {
    fn schema_name() -> Cow<'static, str> {
        "Upstream".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "oneOf": [
                { "type": "integer", "minimum": 1, "maximum": 65535 },
                { "type": "string", "pattern": "^http://[^/]+:[0-9]+/?$" }
            ]
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Routes(pub Vec<(String, Upstream)>);

impl<'de> Deserialize<'de> for Routes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let found = std::collections::BTreeMap::<String, Upstream>::deserialize(deserializer)?;
        if let Some(path) = found.keys().find(|path| !path.starts_with('/')) {
            return Err(de::Error::custom(format!(
                "a route has to be a path that starts with /, such as \"/api\", not \"{path}\""
            )));
        }
        Ok(Self(found.into_iter().collect()))
    }
}

impl JsonSchema for Routes {
    fn schema_name() -> Cow<'static, str> {
        "Routes".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let upstream = generator.subschema_for::<Upstream>();
        json_schema!({
            "type": "object",
            "propertyNames": { "pattern": "^/" },
            "additionalProperties": upstream
        })
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::time::Duration;

    use super::{Age, Concurrency, Size, Timeout};

    #[test]
    fn reads_counts_shares_ages_and_sizes() {
        let cores = NonZeroUsize::new(8).expect("eight");
        let tasks = |text| Concurrency::parse(text).map(|found| found.tasks(cores).get());
        assert_eq!(tasks("3"), Some(3));
        assert_eq!(tasks("50%"), Some(4));
        assert_eq!(tasks("1%"), Some(1));
        assert_eq!(tasks("0"), None);
        assert_eq!(tasks("0%"), None);
        assert_eq!(Age::parse("2d"), Some(Age(Duration::from_hours(48))));
        assert_eq!(Age::parse("12h"), Some(Age(Duration::from_hours(12))));
        assert_eq!(Age::parse("12"), None);
        assert_eq!(Age::parse("18446744073709551615h"), None);
        assert_eq!(Age::parse("18446744073709551615d"), None);
        assert_eq!(Size::parse("20GB"), Some(Size(20_000_000_000)));
        assert_eq!(Size::parse("500 MB"), Some(Size(500_000_000)));
        assert_eq!(Size::parse("20G"), None);
        assert_eq!(Age(Duration::from_hours(48)).to_string(), "2d");
        assert_eq!(Age(Duration::from_hours(5)).to_string(), "5h");
        assert_eq!(Size(20_000_000_000).to_string(), "20GB");
        assert_eq!(Concurrency::Share(cores).to_string(), "8%");
    }

    #[test]
    fn reads_timeouts_in_seconds_or_minutes() {
        assert_eq!(
            Timeout::parse("30s"),
            Some(Timeout(Duration::from_secs(30)))
        );
        assert_eq!(Timeout::parse("2m"), Some(Timeout(Duration::from_mins(2))));
        assert_eq!(Timeout::parse("0s"), None);
        assert_eq!(Timeout::parse("30"), None);
        assert_eq!(Timeout::parse("1h"), Some(Timeout(Duration::from_hours(1))));
        assert_eq!(Timeout::parse("1d"), None);
        assert_eq!(Timeout(Duration::from_secs(7200)).to_string(), "2h");
        assert_eq!(Timeout::parse("18446744073709551615m"), None);
        assert_eq!(Timeout(Duration::from_secs(120)).to_string(), "2m");
        assert_eq!(Timeout(Duration::from_secs(90)).to_string(), "90s");
    }
}
