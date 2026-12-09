use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axle_hash::Hash;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use sha2::Sha256;
use ureq::http::{Response, StatusCode};
use ureq::{Agent, Body, RequestBuilder};

use crate::http::{agent, body, unreachable};
use crate::remote::{Failure, Store};
use crate::{Removed, old};

const VERSION: &str = "2025-11-05";
const ENTRY: &str = "axle";
pub const SCHEME: &str = "azure://";

#[derive(Debug)]
enum Access {
    Key(Vec<u8>),
    Signature(String),
    Anonymous,
}

#[derive(Debug)]
pub struct Container {
    agent: Agent,
    account: String,
    endpoint: String,
    name: String,
    prefix: String,
    access: Access,
    timeout: Duration,
}

struct Request<'a> {
    method: &'a str,
    path: &'a str,
    query: &'a [(&'a str, &'a str)],
    length: usize,
    date: &'a str,
    blob_type: Option<&'a str>,
}

struct Listed {
    name: String,
    changed: Option<SystemTime>,
    size: u64,
}

impl Container {
    pub fn new(
        url: &str,
        timeout: Duration,
        variable: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, String> {
        let variable = |name: &str| variable(name).filter(|value| !value.trim().is_empty());
        let place = url
            .strip_prefix(SCHEME)
            .ok_or_else(|| format!("{url} doesn't start with {SCHEME}"))?;
        let mut parts = place.splitn(3, '/');
        let account = parts.next().unwrap_or_default();
        let container = parts.next().unwrap_or_default();
        if account.is_empty() || container.is_empty() {
            return Err(format!("{url} names no storage account and container"));
        }
        let access = if let Some(key) = variable("AZURE_STORAGE_KEY") {
            Access::Key(
                STANDARD
                    .decode(key.trim())
                    .map_err(|_| "AZURE_STORAGE_KEY isn't a base64 account key".to_owned())?,
            )
        } else if let Some(signature) = variable("AZURE_STORAGE_SAS_TOKEN") {
            Access::Signature(signature.trim().trim_start_matches('?').to_owned())
        } else {
            Access::Anonymous
        };
        let endpoint = variable("AZURE_STORAGE_ENDPOINT")
            .unwrap_or_else(|| format!("https://{account}.blob.core.windows.net"));
        Ok(Self {
            agent: agent(timeout),
            account: account.to_owned(),
            endpoint: endpoint.trim_end_matches('/').to_owned(),
            name: container.to_owned(),
            prefix: parts
                .next()
                .unwrap_or_default()
                .trim_matches('/')
                .to_owned(),
            access,
            timeout,
        })
    }

    fn folder(&self, team: &str) -> String {
        if self.prefix.is_empty() {
            format!("{team}/")
        } else {
            format!("{}/{team}/", self.prefix)
        }
    }

    fn blob(&self, team: &str, hash: &Hash) -> String {
        format!("{}/{}{hash}.{ENTRY}", self.name, self.folder(team))
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        bytes: Option<&[u8]>,
    ) -> Result<Response<Body>, Failure> {
        let mut pairs: Vec<String> = query
            .iter()
            .map(|(name, value)| format!("{name}={}", utf8_percent_encode(value, NON_ALPHANUMERIC)))
            .collect();
        if let Access::Signature(signature) = &self.access {
            pairs.push(signature.clone());
        }
        let mut url = format!("{}/{path}", self.endpoint);
        if !pairs.is_empty() {
            url = format!("{url}?{}", pairs.join("&"));
        }
        let date = httpdate::fmt_http_date(SystemTime::now());
        let blob_type = bytes.map(|_| "BlockBlob");
        let authorization = match &self.access {
            Access::Key(key) => Some(sign(
                key,
                &self.account,
                &Request {
                    method,
                    path: &url_path(&url),
                    query,
                    length: bytes.map_or(0, <[u8]>::len),
                    date: &date,
                    blob_type,
                },
            )),
            Access::Signature(_) | Access::Anonymous => None,
        };
        let authorization = authorization.as_deref();
        let sent = match (method, bytes) {
            ("PUT", Some(bytes)) => headed(self.agent.put(&url), &date, authorization)
                .header("x-ms-blob-type", "BlockBlob")
                .send(bytes),
            ("DELETE", _) => headed(self.agent.delete(&url), &date, authorization).call(),
            _ => headed(self.agent.get(&url), &date, authorization).call(),
        };
        sent.map_err(|error| unreachable(&error, self.timeout))
    }

    pub fn get(&self, team: &str, hash: &Hash) -> Result<Option<Vec<u8>>, Failure> {
        let response = self.send("GET", &self.blob(team, hash), &[], None)?;
        match response.status() {
            StatusCode::OK => body(response, self.timeout).map(Some),
            StatusCode::NOT_FOUND => Ok(None),
            status => Err(refused(status)),
        }
    }

    pub fn put(&self, team: &str, hash: &Hash, bytes: &[u8]) -> Result<(), Failure> {
        let response = self.send("PUT", &self.blob(team, hash), &[], Some(bytes))?;
        match response.status() {
            status if status.is_success() => Ok(()),
            StatusCode::PAYLOAD_TOO_LARGE => Err(Failure::Rejected(
                "the entry is larger than the container takes".to_owned(),
            )),
            status => Err(refused(status)),
        }
    }

    pub fn clean(&self, team: &str, older_than: Option<Duration>) -> Result<Removed, Failure> {
        let now = SystemTime::now();
        let folder = self.folder(team);
        let mut removed = Removed::default();
        let mut marker = String::new();
        loop {
            let mut query = vec![
                ("comp", "list"),
                ("prefix", folder.as_str()),
                ("restype", "container"),
            ];
            if !marker.is_empty() {
                query.push(("marker", marker.as_str()));
            }
            let response = self.send("GET", &self.name, &query, None)?;
            if response.status() != StatusCode::OK {
                return Err(refused(response.status()));
            }
            let text = String::from_utf8_lossy(&body(response, self.timeout)?).into_owned();
            for blob in listed(&text) {
                if blob.name.ends_with(&format!(".{ENTRY}")) && old(blob.changed, older_than, now) {
                    let response =
                        self.send("DELETE", &format!("{}/{}", self.name, blob.name), &[], None)?;
                    match response.status() {
                        status if status.is_success() || status == StatusCode::NOT_FOUND => {}
                        status => return Err(refused(status)),
                    }
                    removed.entries += 1;
                    removed.bytes += blob.size;
                }
            }
            match element(&text, "NextMarker") {
                Some(next) if !next.is_empty() => marker = unescaped(next),
                _ => return Ok(removed),
            }
        }
    }
}

fn element<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&format!("</{tag}>"))?;
    Some(&text[start..start + end])
}

fn unescaped(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn listed(text: &str) -> Vec<Listed> {
    text.split("<Blob>")
        .skip(1)
        .filter_map(|blob| {
            let blob = blob.split("</Blob>").next().unwrap_or(blob);
            Some(Listed {
                name: unescaped(element(blob, "Name")?),
                changed: element(blob, "Last-Modified")
                    .and_then(|time| httpdate::parse_http_date(time).ok()),
                size: element(blob, "Content-Length")
                    .and_then(|size| size.parse().ok())
                    .unwrap_or_default(),
            })
        })
        .collect()
}

fn headed<B>(
    request: RequestBuilder<B>,
    date: &str,
    authorization: Option<&str>,
) -> RequestBuilder<B> {
    let request = request
        .header("x-ms-date", date)
        .header("x-ms-version", VERSION);
    match authorization {
        Some(authorization) => request.header("Authorization", authorization),
        None => request,
    }
}

fn url_path(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let path = rest.find('/').map_or("/", |start| &rest[start..]);
    path.split_once('?')
        .map_or(path, |(path, _)| path)
        .to_owned()
}

fn sign(key: &[u8], account: &str, request: &Request<'_>) -> String {
    let length = if request.length == 0 {
        String::new()
    } else {
        request.length.to_string()
    };
    let mut headers = Vec::new();
    if let Some(blob_type) = request.blob_type {
        headers.push(format!("x-ms-blob-type:{blob_type}"));
    }
    headers.push(format!("x-ms-date:{}", request.date));
    headers.push(format!("x-ms-version:{VERSION}"));
    let mut query = request.query.to_vec();
    query.sort_unstable();
    let mut text = format!(
        "{}\n\n\n{length}\n\n\n\n\n\n\n\n\n{}\n/{account}{}",
        request.method,
        headers.join("\n"),
        request.path
    );
    for (name, value) in query {
        let _ = write!(text, "\n{name}:{value}");
    }
    let mut mac = <Hmac<Sha256>>::new_from_slice(key).expect("HMAC takes a key of any length");
    mac.update(text.as_bytes());
    format!(
        "SharedKey {account}:{}",
        STANDARD.encode(mac.finalize().into_bytes())
    )
}

fn refused(status: StatusCode) -> Failure {
    Failure::Unreachable(match status {
        StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => {
            "the container refused the key in AZURE_STORAGE_KEY or the token in AZURE_STORAGE_SAS_TOKEN"
                .to_owned()
        }
        status => format!("the container answered {status}"),
    })
}

#[derive(Debug)]
pub struct Azure {
    container: Arc<Container>,
    team: String,
}

impl Azure {
    #[must_use]
    pub fn new(container: Arc<Container>, team: &str) -> Self {
        Self {
            container,
            team: team.to_owned(),
        }
    }
}

impl Store for Azure {
    fn get(&self, hash: &Hash) -> Result<Option<Vec<u8>>, Failure> {
        self.container.get(&self.team, hash)
    }

    fn put(&self, hash: &Hash, bytes: &[u8]) -> Result<(), Failure> {
        self.container.put(&self.team, hash, bytes)
    }

    fn clean(&self, older_than: Option<Duration>) -> Result<Removed, Failure> {
        self.container.clean(&self.team, older_than)
    }
}
