use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axle_hash::Hash;
use rusty_s3::actions::ListObjectsV2;
use rusty_s3::{Credentials, S3Action, UrlStyle};
use ureq::Agent;
use ureq::http::StatusCode;

use crate::http::{agent, body, unreachable};
use crate::remote::{Failure, Store};
use crate::{Removed, old};

const SIGNED_FOR: Duration = Duration::from_mins(15);
const REGION: &str = "us-east-1";
const ENTRY: &str = "axle";

#[derive(Debug)]
pub struct Bucket {
    agent: Agent,
    place: rusty_s3::Bucket,
    credentials: Option<Credentials>,
    prefix: String,
    timeout: Duration,
}

impl Bucket {
    pub fn new(
        url: &str,
        timeout: Duration,
        variable: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, String> {
        let variable = |name: &str| variable(name).filter(|value| !value.trim().is_empty());
        let place = url
            .strip_prefix("s3://")
            .ok_or_else(|| format!("{url} doesn't start with s3://"))?;
        let (name, prefix) = place.split_once('/').unwrap_or((place, ""));
        if name.is_empty() {
            return Err(format!("{url} names no bucket"));
        }
        let region = variable("AWS_REGION")
            .or_else(|| variable("AWS_DEFAULT_REGION"))
            .unwrap_or_else(|| REGION.to_owned());
        let custom = variable("AWS_ENDPOINT_URL_S3").or_else(|| variable("AWS_ENDPOINT_URL"));
        let (endpoint, style) = match custom {
            Some(endpoint) => (endpoint, UrlStyle::Path),
            None => (
                format!("https://s3.{region}.amazonaws.com"),
                UrlStyle::VirtualHost,
            ),
        };
        let endpoint = endpoint
            .parse()
            .map_err(|error| format!("the endpoint {endpoint} isn't an address: {error}"))?;
        let bucket = rusty_s3::Bucket::new(endpoint, style, name.to_owned(), region)
            .map_err(|error| format!("the bucket {name} can't be used: {error}"))?;
        let credentials = variable("AWS_ACCESS_KEY_ID")
            .zip(variable("AWS_SECRET_ACCESS_KEY"))
            .map(|(key, secret)| match variable("AWS_SESSION_TOKEN") {
                Some(token) => Credentials::new_with_token(key, secret, token),
                None => Credentials::new(key, secret),
            });
        Ok(Self {
            agent: agent(timeout),
            timeout,
            place: bucket,
            credentials,
            prefix: prefix.trim_matches('/').to_owned(),
        })
    }

    fn folder(&self, team: &str) -> String {
        if self.prefix.is_empty() {
            format!("{team}/")
        } else {
            format!("{}/{team}/", self.prefix)
        }
    }

    fn key(&self, team: &str, hash: &Hash) -> String {
        format!("{}{hash}.{ENTRY}", self.folder(team))
    }

    pub fn get(&self, team: &str, hash: &Hash) -> Result<Option<Vec<u8>>, Failure> {
        let key = self.key(team, hash);
        let url = self
            .place
            .get_object(self.credentials.as_ref(), &key)
            .sign(SIGNED_FOR);
        let response = self
            .agent
            .get(url.as_str())
            .call()
            .map_err(|error| unreachable(&error, self.timeout))?;
        match response.status() {
            StatusCode::OK => body(response, self.timeout).map(Some),
            StatusCode::NOT_FOUND => Ok(None),
            status => Err(refused(status)),
        }
    }

    pub fn exists(&self, team: &str, hash: &Hash) -> Result<bool, Failure> {
        let key = self.key(team, hash);
        let url = self
            .place
            .head_object(self.credentials.as_ref(), &key)
            .sign(SIGNED_FOR);
        let response = self
            .agent
            .head(url.as_str())
            .call()
            .map_err(|error| unreachable(&error, self.timeout))?;
        match response.status() {
            StatusCode::OK => Ok(true),
            StatusCode::NOT_FOUND => Ok(false),
            status => Err(refused(status)),
        }
    }

    pub fn put(&self, team: &str, hash: &Hash, bytes: &[u8]) -> Result<(), Failure> {
        let key = self.key(team, hash);
        let url = self
            .place
            .put_object(self.credentials.as_ref(), &key)
            .sign(SIGNED_FOR);
        let response = self
            .agent
            .put(url.as_str())
            .send(bytes)
            .map_err(|error| unreachable(&error, self.timeout))?;
        match response.status() {
            status if status.is_success() => Ok(()),
            StatusCode::PAYLOAD_TOO_LARGE => Err(Failure::Rejected(
                "the entry is larger than the bucket takes".to_owned(),
            )),
            status => Err(refused(status)),
        }
    }

    pub fn clean(&self, team: &str, older_than: Option<Duration>) -> Result<Removed, Failure> {
        let now = SystemTime::now();
        let folder = self.folder(team);
        let mut removed = Removed::default();
        let mut next: Option<String> = None;
        loop {
            let mut list = self.place.list_objects_v2(self.credentials.as_ref());
            list.with_prefix(folder.as_str());
            if let Some(token) = &next {
                list.with_continuation_token(token.as_str());
            }
            let url = list.sign(SIGNED_FOR);
            let response = self
                .agent
                .get(url.as_str())
                .call()
                .map_err(|error| unreachable(&error, self.timeout))?;
            if response.status() != StatusCode::OK {
                return Err(refused(response.status()));
            }
            let text = String::from_utf8_lossy(&body(response, self.timeout)?).into_owned();
            let listed = ListObjectsV2::parse_response(&text).map_err(|error| {
                Failure::Unreachable(format!(
                    "the bucket's list of entries can't be read: {error}"
                ))
            })?;
            for object in listed.contents {
                let changed = object
                    .last_modified
                    .as_deref()
                    .and_then(|time| time.parse::<jiff::Timestamp>().ok())
                    .and_then(|time| SystemTime::try_from(time).ok());
                if object.key.ends_with(&format!(".{ENTRY}")) && old(changed, older_than, now) {
                    self.delete(&object.key)?;
                    removed.entries += 1;
                    removed.bytes += object.size.unwrap_or_default();
                }
            }
            match listed.next_continuation_token {
                Some(token) => next = Some(token),
                None => return Ok(removed),
            }
        }
    }

    pub fn remove(&self, team: &str, hash: &Hash) -> Result<(), Failure> {
        self.delete(&self.key(team, hash))
    }

    fn delete(&self, key: &str) -> Result<(), Failure> {
        let url = self
            .place
            .delete_object(self.credentials.as_ref(), key)
            .sign(SIGNED_FOR);
        let response = self
            .agent
            .delete(url.as_str())
            .call()
            .map_err(|error| unreachable(&error, self.timeout))?;
        match response.status() {
            status if status.is_success() || status == StatusCode::NOT_FOUND => Ok(()),
            status => Err(refused(status)),
        }
    }
}

fn refused(status: StatusCode) -> Failure {
    Failure::Unreachable(match status {
        StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => {
            "the bucket refused the credentials in AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY"
                .to_owned()
        }
        status => format!("the bucket answered {status}"),
    })
}

#[derive(Debug)]
pub struct S3 {
    bucket: Arc<Bucket>,
    team: String,
}

impl S3 {
    #[must_use]
    pub fn new(bucket: Arc<Bucket>, team: &str) -> Self {
        Self {
            bucket,
            team: team.to_owned(),
        }
    }
}

impl Store for S3 {
    fn get(&self, hash: &Hash) -> Result<Option<Vec<u8>>, Failure> {
        self.bucket.get(&self.team, hash)
    }

    fn put(&self, hash: &Hash, bytes: &[u8]) -> Result<(), Failure> {
        self.bucket.put(&self.team, hash, bytes)
    }

    fn clean(&self, older_than: Option<Duration>) -> Result<Removed, Failure> {
        self.bucket.clean(&self.team, older_than)
    }
}
