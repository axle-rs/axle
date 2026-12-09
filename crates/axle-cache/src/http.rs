use std::sync::Arc;
use std::time::Duration;

use axle_hash::Hash;
use serde::Deserialize;
use ureq::Agent;
use ureq::http::{Response, StatusCode};
use ureq::tls::TlsConfig;

use crate::Removed;
use crate::remote::{Failure, Store, timed_out};

pub const TIMEOUT: Duration = Duration::from_secs(30);
pub const READ_ONLY: &str = "the token may only read";
const LARGEST: u64 = 4 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    ReadWrite,
}

#[derive(Deserialize)]
struct Status {
    access: String,
}

#[derive(Deserialize)]
struct Problem {
    error: String,
}

#[derive(Debug)]
pub struct Http {
    agent: Agent,
    base: String,
    team: String,
    token: Option<String>,
    timeout: Duration,
}

impl Http {
    #[must_use]
    pub fn new(url: &str, team: &str, token: Option<String>, timeout: Duration) -> Self {
        Self {
            agent: agent(timeout),
            base: url.trim_end_matches('/').to_owned(),
            team: team.to_owned(),
            token,
            timeout,
        }
    }

    fn address(&self, path: &str) -> String {
        format!("{}/v1/{path}?team={}", self.base, self.team)
    }

    fn authorized<B>(&self, request: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
        match &self.token {
            Some(token) => request.header("Authorization", format!("Bearer {token}")),
            None => request,
        }
    }

    pub fn access(&self) -> Result<Access, Failure> {
        let mut response = self
            .authorized(self.agent.get(self.address("status")))
            .call()
            .map_err(|error| unreachable(&error, self.timeout))?;
        if response.status() != StatusCode::OK {
            return Err(refused(response.status(), reason(response)));
        }
        let status: Status = response
            .body_mut()
            .read_json()
            .map_err(|error| answer(&error, self.timeout))?;
        match status.access.as_str() {
            "r" => Ok(Access::Read),
            "rw" => Ok(Access::ReadWrite),
            other => Err(Failure::Unreachable(format!(
                "the server answered with the access \"{other}\", which Axle doesn't know"
            ))),
        }
    }
}

pub(crate) fn agent(timeout: Duration) -> Agent {
    Agent::config_builder()
        .http_status_as_error(false)
        .timeout_resolve(Some(timeout))
        .timeout_connect(Some(timeout))
        .timeout_per_read(Some(timeout))
        .timeout_per_write(Some(timeout))
        .tls_config(tls())
        .user_agent(concat!("axle/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

#[must_use]
#[expect(
    deprecated,
    reason = "ring keeps a C library out of the build, which aws-lc-rs would bring"
)]
pub fn tls() -> TlsConfig {
    TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build()
}

const fn stalled(error: &ureq::Error) -> bool {
    matches!(error, ureq::Error::Timeout(_))
}

pub(crate) fn unreachable(error: &ureq::Error, timeout: Duration) -> Failure {
    if stalled(error) {
        timed_out(timeout)
    } else {
        Failure::Unreachable(error.to_string())
    }
}

fn answer(error: &ureq::Error, timeout: Duration) -> Failure {
    if stalled(error) {
        timed_out(timeout)
    } else {
        Failure::Unreachable(format!("the server's answer couldn't be read: {error}"))
    }
}

fn reason(mut response: Response<ureq::Body>) -> Option<String> {
    response
        .body_mut()
        .read_json::<Problem>()
        .ok()
        .map(|problem| problem.error)
}

fn refused(status: StatusCode, reason: Option<String>) -> Failure {
    Failure::Unreachable(match (status, reason) {
        (StatusCode::UNAUTHORIZED, _) => {
            "the server refused the token; log in with axle login or set AXLE_REMOTE_CACHE_TOKEN"
                .to_owned()
        }
        (StatusCode::FORBIDDEN, Some(reason)) => format!("the server refused the token: {reason}"),
        (StatusCode::FORBIDDEN, None) => "the server refused the token for this team".to_owned(),
        (status, _) => format!("the server answered {status}"),
    })
}

pub(crate) fn body(
    mut response: Response<ureq::Body>,
    timeout: Duration,
) -> Result<Vec<u8>, Failure> {
    response
        .body_mut()
        .with_config()
        .limit(LARGEST)
        .read_to_vec()
        .map_err(|error| answer(&error, timeout))
}

impl Store for Http {
    fn get(&self, hash: &Hash) -> Result<Option<Vec<u8>>, Failure> {
        let response = self
            .authorized(self.agent.get(self.address(&format!("cache/{hash}"))))
            .call()
            .map_err(|error| unreachable(&error, self.timeout))?;
        match response.status() {
            StatusCode::OK => body(response, self.timeout).map(Some),
            StatusCode::NOT_FOUND => Ok(None),
            status => Err(refused(status, reason(response))),
        }
    }

    fn put(&self, hash: &Hash, bytes: &[u8]) -> Result<(), Failure> {
        let response = self
            .authorized(self.agent.put(self.address(&format!("cache/{hash}"))))
            .header("Content-Type", "application/octet-stream")
            .send(bytes)
            .map_err(|error| unreachable(&error, self.timeout))?;
        match response.status() {
            status if status.is_success() => Ok(()),
            StatusCode::PAYLOAD_TOO_LARGE => Err(Failure::Rejected(
                "the entry is larger than the server takes".to_owned(),
            )),
            StatusCode::FORBIDDEN => Err(forbidden(response)),
            status => Err(refused(status, reason(response))),
        }
    }

    fn clean(&self, older_than: Option<Duration>) -> Result<Removed, Failure> {
        let mut address = self.address("cache");
        if let Some(age) = older_than {
            address = format!("{address}&olderThan={}", age.as_secs());
        }
        let mut response = self
            .authorized(self.agent.delete(address))
            .call()
            .map_err(|error| unreachable(&error, self.timeout))?;
        match response.status() {
            StatusCode::OK => response
                .body_mut()
                .read_json()
                .map_err(|error| answer(&error, self.timeout)),
            StatusCode::FORBIDDEN => Err(forbidden(response)),
            status => Err(refused(status, reason(response))),
        }
    }
}

fn forbidden(response: Response<ureq::Body>) -> Failure {
    match reason(response) {
        Some(reason) if reason != READ_ONLY => refused(StatusCode::FORBIDDEN, Some(reason)),
        _ => Failure::ReadOnly,
    }
}
