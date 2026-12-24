use std::time::Duration;

use ureq::Agent;

const GITHUB_API: &str = "https://api.github.com";
const GITHUB_API_VARIABLE: &str = "GITHUB_API_URL";

pub(crate) fn agent(timeout: Duration) -> Agent {
    Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .tls_config(axle_cache::tls())
        .user_agent(concat!("axle/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

pub(crate) fn github_api() -> String {
    std::env::var(GITHUB_API_VARIABLE).unwrap_or_else(|_| GITHUB_API.to_owned())
}
