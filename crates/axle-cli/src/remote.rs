use std::io::{self, BufRead, IsTerminal};
use std::process::ExitCode;

use axle_cache::{Access, Http};
use axle_config::Config;
use axle_engine::remote::{self, Kind, Saved};
use axle_engine::{Failed, edits};
use axle_ui::BOLD;

use crate::output;
use crate::repository::{self, Plugins};
use crate::settings::{self, REMOTE_TOKEN, REMOTE_URL, variable};

fn given_url(given: Option<String>) -> Option<String> {
    given.or_else(|| variable(REMOTE_URL))
}

fn configured_url(config: &Config) -> Result<String, Failed> {
    config
        .cache
        .remote
        .url
        .as_ref()
        .map(|url| url.value.clone())
        .ok_or_else(|| {
            Failed::new(
                "remote-cache-not-set",
                &"no remote cache is set up, and no address was given",
                "Give the server's address, such as axle login https://cache.example.com, or add one with axle link.",
            )
        })
}

fn read_token() -> Result<String, Failed> {
    let failed = |error: io::Error| {
        Failed::new(
            "could-not-read",
            &format!("the token couldn't be read: {error}"),
            "Type the token when asked, or pipe it in, such as echo $TOKEN | axle login <url>.",
        )
    };
    let token = if io::stdin().is_terminal() {
        rpassword::prompt_password("Token: ").map_err(failed)?
    } else {
        let mut line = String::new();
        io::stdin().lock().read_line(&mut line).map_err(failed)?;
        line
    };
    let token = token.trim().to_owned();
    if token.is_empty() {
        return Err(Failed::new(
            "invalid-value",
            &"the token is empty",
            "Ask whoever runs the server for a token.",
        ));
    }
    Ok(token)
}

fn login(url: Option<String>, team: Option<String>) -> Result<String, Failed> {
    let (url, config) = match (given_url(url), repository::configured(Plugins::Optional)) {
        (Some(url), configured) => (url, configured.ok().map(|(_, config)| config)),
        (None, Ok((_, config))) => (configured_url(&config)?, Some(config)),
        (None, Err(failed)) => return Err(failed),
    };
    if remote::kind(&url) != Kind::Server {
        return Err(Failed::new(
            "invalid-value",
            &format!("{url} isn't the address of a server, so it takes no token"),
            "Log in to an http:// or https:// address. A bucket uses the AWS_* variables, and a folder needs nothing.",
        ));
    }
    let remote = config.map(|config| config.cache.remote);
    let team = settings::team(
        team,
        remote
            .as_ref()
            .and_then(|remote| remote.team.as_ref().map(|team| team.value.clone())),
    )?;
    let timeout = settings::timeout(remote.as_ref().and_then(|remote| remote.timeout.as_ref()))?;
    let token = read_token()?;
    let access = Http::new(&url, &team, Some(token.clone()), timeout)
        .access()
        .map_err(|failure| {
            Failed::new(
                "remote-cache-login-failed",
                &format!("couldn't log in to {url}: {failure}"),
                "Check the address and the token, and that the server is running.",
            )
        })?;
    let saved = Saved::new(variable)?;
    saved.save(&url, &token)?;
    let may = match access {
        Access::Read => "read from",
        Access::ReadWrite => "read from and write to",
    };
    Ok(format!(
        "Logged in to {BOLD}{}{BOLD:#}: this token may {may} the cache. It's saved in {}.",
        remote::key(&url),
        saved.path().display()
    ))
}

fn logout(url: Option<String>) -> Result<String, Failed> {
    let url = match given_url(url) {
        Some(url) => url,
        None => configured_url(&repository::configured(Plugins::Optional)?.1)?,
    };
    let forgotten = Saved::new(variable)?.forget(&url)?;
    let mut text = if forgotten {
        format!("Logged out of {BOLD}{}{BOLD:#}.", remote::key(&url))
    } else {
        format!(
            "No token was saved for {BOLD}{}{BOLD:#}.",
            remote::key(&url)
        )
    };
    if variable(REMOTE_TOKEN).is_some() {
        text.push(' ');
        text.push_str(REMOTE_TOKEN);
        text.push_str(" is still set.");
    }
    Ok(text)
}

fn link(url: &str, team: Option<&str>, reports: bool) -> Result<String, Failed> {
    let workspace = repository::discover()?;
    let linked = remote::link(&workspace.root, url, team, reports)?;
    edits::write(&workspace.root, std::slice::from_ref(&linked.change))?;
    let team = linked.team.map_or_else(String::new, |team| {
        format!(" for the team {BOLD}{team}{BOLD:#}")
    });
    let next = if remote::kind(&linked.url) == Kind::Server {
        format!(" Log in with axle login, or set {REMOTE_TOKEN} in CI.")
    } else {
        String::new()
    };
    let sent = if reports {
        " A report of each run goes there too."
    } else {
        ""
    };
    Ok(format!(
        "Linked this repository to the remote cache at {BOLD}{}{BOLD:#}{team} and saved the address in axle.toml.{sent}{next}",
        linked.url
    ))
}

fn unlink() -> Result<String, Failed> {
    let workspace = repository::discover()?;
    let Some((url, change)) = remote::unlink(&workspace.root)? else {
        return Ok("This repository isn't linked to a remote cache in axle.toml.".to_owned());
    };
    edits::write(&workspace.root, std::slice::from_ref(&change))?;
    let place = if url.is_empty() {
        String::new()
    } else {
        format!(" at {BOLD}{url}{BOLD:#}")
    };
    Ok(format!(
        "Unlinked this repository from the remote cache{place}: [cache.remote] is gone from axle.toml. Any token saved with axle login stays until axle logout."
    ))
}

pub(crate) fn run_unlink() -> ExitCode {
    output::finish(unlink(), false)
}

pub(crate) fn run_login(url: Option<String>, team: Option<String>) -> ExitCode {
    output::finish(login(url, team), false)
}

pub(crate) fn run_logout(url: Option<String>) -> ExitCode {
    output::finish(logout(url), false)
}

pub(crate) fn run_link(url: &str, team: Option<&str>, reports: bool) -> ExitCode {
    output::finish(link(url, team, reports), false)
}
