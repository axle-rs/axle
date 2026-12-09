use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axle_config::{Age, Size, Timeout};
use sha2::{Digest, Sha256};

const ADDRESS: &str = "0.0.0.0:8080";
const STORAGE: &str = "data";
const MAX_AGE: Duration = Duration::from_hours(14 * 24);
const MAX_SIZE: u64 = 100_000_000_000;
const MAX_ENTRY: u64 = 1_000_000_000;
const SHORTEST_TOKEN: usize = 16;
const HEADER_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_CONNECTIONS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    ReadWrite,
}

impl Access {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Read => "r",
            Self::ReadWrite => "rw",
        }
    }
}

#[derive(Clone)]
pub struct Token {
    pub name: String,
    pub access: Access,
    pub teams: Option<Vec<String>>,
    digest: [u8; 32],
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Token")
            .field("name", &self.name)
            .field("access", &self.access)
            .field("teams", &self.teams)
            .finish_non_exhaustive()
    }
}

impl Token {
    #[must_use]
    pub fn new(name: &str, access: Access, teams: Option<Vec<String>>, secret: &str) -> Self {
        Self {
            name: name.to_owned(),
            access,
            teams,
            digest: digest(secret),
        }
    }

    pub(crate) fn may_use(&self, team: &str) -> bool {
        self.teams
            .as_ref()
            .is_none_or(|teams| teams.iter().any(|allowed| allowed == team))
    }

    pub(crate) fn matches(&self, secret: &str) -> bool {
        let given = digest(secret);
        self.digest
            .iter()
            .zip(given)
            .fold(0, |difference, (a, b)| difference | (a ^ b))
            == 0
    }
}

fn digest(secret: &str) -> [u8; 32] {
    Sha256::digest(secret.as_bytes()).into()
}

#[derive(Debug, Clone)]
pub enum Place {
    Folder(PathBuf),
    Bucket(Arc<axle_cache::Bucket>),
}

#[derive(Debug, Clone)]
pub struct Config {
    pub address: SocketAddr,
    pub storage: Place,
    pub tokens: Vec<Token>,
    pub open: bool,
    pub max_age: Duration,
    pub max_size: u64,
    pub max_entry: u64,
    pub header_timeout: Duration,
    pub max_connections: usize,
}

impl Config {
    pub fn from_env(read: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let read = |name: &str| read(name).filter(|value| !value.is_empty());
        let address = read("AXLE_SERVER_ADDRESS")
            .unwrap_or_else(|| ADDRESS.to_owned())
            .parse()
            .map_err(|_| "AXLE_SERVER_ADDRESS isn't an address such as 0.0.0.0:8080".to_owned())?;
        let storage = read("AXLE_SERVER_STORAGE").unwrap_or_else(|| STORAGE.to_owned());
        let storage = if storage.starts_with("s3://") {
            let bucket = axle_cache::Bucket::new(&storage, axle_cache::TIMEOUT, read)
                .map_err(|reason| format!("AXLE_SERVER_STORAGE can't be used: {reason}"))?;
            Place::Bucket(Arc::new(bucket))
        } else {
            Place::Folder(PathBuf::from(storage))
        };
        let tokens = read("AXLE_SERVER_TOKENS")
            .map(|text| tokens(&text))
            .transpose()?
            .unwrap_or_default();
        let open = match read("AXLE_SERVER_OPEN").as_deref() {
            None | Some("0") => false,
            Some("1") => true,
            Some(_) => return Err("AXLE_SERVER_OPEN must be 1 or 0".to_owned()),
        };
        if open && !tokens.is_empty() {
            return Err("AXLE_SERVER_OPEN=1 and AXLE_SERVER_TOKENS are both set, so it isn't clear whether the server is meant to be open; set only one".to_owned());
        }
        if tokens.is_empty() && !open {
            return Err("AXLE_SERVER_TOKENS lists no tokens, so anyone could read and write the cache; list tokens, or set AXLE_SERVER_OPEN=1 if the server is meant to be open".to_owned());
        }
        Ok(Self {
            address,
            storage,
            tokens,
            open,
            max_age: read("AXLE_SERVER_MAX_AGE")
                .map(|text| days(&text))
                .transpose()?
                .unwrap_or(MAX_AGE),
            max_size: read("AXLE_SERVER_MAX_SIZE")
                .map(|text| size("AXLE_SERVER_MAX_SIZE", &text))
                .transpose()?
                .unwrap_or(MAX_SIZE),
            max_entry: read("AXLE_SERVER_MAX_ENTRY")
                .map(|text| size("AXLE_SERVER_MAX_ENTRY", &text))
                .transpose()?
                .unwrap_or(MAX_ENTRY),
            header_timeout: read("AXLE_SERVER_HEADER_TIMEOUT")
                .map(|text| {
                    Timeout::parse(&text).map(|timeout| timeout.0).ok_or_else(|| {
                        format!("AXLE_SERVER_HEADER_TIMEOUT is \"{text}\"; use seconds or minutes such as 30s or 2m")
                    })
                })
                .transpose()?
                .unwrap_or(HEADER_TIMEOUT),
            max_connections: read("AXLE_SERVER_MAX_CONNECTIONS")
                .map(|text| {
                    text.parse().ok().filter(|count| *count > 0).ok_or_else(|| {
                        format!("AXLE_SERVER_MAX_CONNECTIONS is \"{text}\"; use a number above zero such as 1024")
                    })
                })
                .transpose()?
                .unwrap_or(MAX_CONNECTIONS),
        })
    }
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let mut tokens: Vec<Token> = Vec::new();
    for (position, item) in text
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .enumerate()
    {
        let mut parts = item.splitn(3, ':');
        let (Some(name), Some(access), Some(secret)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(format!(
                "item {} of AXLE_SERVER_TOKENS isn't name:access:token",
                position + 1
            ));
        };
        let (access, teams) = match access.split_once('@') {
            Some((access, teams)) => (access, Some(allowed(name, teams)?)),
            None => (access, None),
        };
        let access = match access {
            "r" => Access::Read,
            "rw" => Access::ReadWrite,
            _ => {
                return Err(format!(
                    "the token {name} in AXLE_SERVER_TOKENS has an access other than r or rw"
                ));
            }
        };
        if secret.len() < SHORTEST_TOKEN {
            return Err(format!(
                "the token {name} in AXLE_SERVER_TOKENS is shorter than {SHORTEST_TOKEN} characters"
            ));
        }
        if tokens.iter().any(|token| token.name == name) {
            return Err(format!("AXLE_SERVER_TOKENS names {name} twice"));
        }
        tokens.push(Token::new(name, access, teams, secret));
    }
    Ok(tokens)
}

fn allowed(name: &str, teams: &str) -> Result<Vec<String>, String> {
    teams
        .split('+')
        .map(|team| {
            if axle_cache::valid_team(team) {
                Ok(team.to_owned())
            } else {
                Err(format!(
                    "the token {name} in AXLE_SERVER_TOKENS names the team \"{team}\", which isn't a valid team"
                ))
            }
        })
        .collect()
}

fn days(text: &str) -> Result<Duration, String> {
    Age::parse(text)
        .map(|age| age.0)
        .filter(|age| !age.is_zero())
        .ok_or_else(|| {
            format!("AXLE_SERVER_MAX_AGE is \"{text}\"; use days or hours such as 14d or 12h")
        })
}

fn size(name: &str, text: &str) -> Result<u64, String> {
    Size::parse(text)
        .map(|size| size.0)
        .filter(|size| *size > 0)
        .ok_or_else(|| format!("{name} is \"{text}\"; use a size such as 500MB or 100GB"))
}
