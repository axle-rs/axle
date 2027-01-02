use std::process::ExitCode;
use std::time::{Duration, SystemTime};

use axle_cache::{Cache, Mode};
use axle_config::{Config, Sourced};
use axle_engine::Failed;
use axle_engine::{caching, remote};
use axle_ui::ask;
use axle_ui::{BOLD, DIM};

use crate::arguments::CacheAction;
use crate::output::{self, counted};
use crate::repository::{self, Plugins};
use crate::settings::{self, CacheFolder};

pub(crate) fn run(action: &CacheAction) -> ExitCode {
    let done = match action {
        CacheAction::Status => status(),
        CacheAction::Clean {
            older_than,
            remote: false,
            ..
        } => clean(older_than.map(|age| age.0)),
        CacheAction::Clean {
            older_than, yes, ..
        } => clean_remote(older_than.map(|age| age.0), *yes),
    };
    output::finish(done, false)
}

fn config() -> Result<Config, Failed> {
    match repository::discover() {
        Ok(mut workspace) => repository::settings(&mut workspace, Plugins::Optional),
        Err(_) => Ok(Config::default()),
    }
}

fn found(config: &Config) -> Result<CacheFolder, Failed> {
    settings::cache_folder(config)?.ok_or_else(caching::no_folder)
}

fn open(found: &CacheFolder, write: bool) -> Result<Cache, Failed> {
    let settings = caching::Settings {
        mode: Mode { read: true, write },
        strict: true,
        folder: Some(found.folder.clone()),
        limits: axle_cache::Limits::default(),
        remote: None,
        footprints: None,
    };
    Cache::open(&caching::folder(&settings)?, settings.mode).map_err(Failed::from)
}

fn from<T>(found: &Sourced<T>) -> String {
    format!("{DIM}({}){DIM:#}", found.from)
}

fn status() -> Result<String, Failed> {
    let found = found(&config()?)?;
    let cache = open(&found, false)?;
    let status = cache.status().map_err(Failed::from)?;
    let last = status.oldest.map_or_else(
        || "nothing stored yet".to_owned(),
        |oldest| ago(SystemTime::now().duration_since(oldest).unwrap_or_default()),
    );
    Ok(format!(
        "{BOLD}Local cache{BOLD:#}\n  {DIM}Folder:{DIM:#}       {} {}\n  {DIM}Entries:{DIM:#}      {}, {}\n  {DIM}Oldest use:{DIM:#}   {last}\n  {DIM}Limits:{DIM:#}       entries unused for {} are removed {}, then the least recently used above {} {}",
        cache.folder().display(),
        from(&found.folder),
        status.entries,
        size(status.bytes),
        ago_limit(found.age.value.0),
        from(&found.age),
        size(found.size.value.0),
        from(&found.size),
    ))
}

fn clean(older_than: Option<Duration>) -> Result<String, Failed> {
    let cache = open(&found(&config()?)?, true)?;
    let removed = cache
        .clean(older_than, SystemTime::now())
        .map_err(Failed::from)?;
    Ok(format!(
        "Removed {} from {}, {}.",
        entries(removed.entries),
        cache.folder().display(),
        size(removed.bytes)
    ))
}

fn clean_remote(older_than: Option<Duration>, yes: bool) -> Result<String, Failed> {
    let settings = settings::place(
        &config()?,
        Mode {
            read: true,
            write: true,
        },
    )?
    .ok_or_else(|| {
        Failed::new(
            "remote-cache-not-set",
            &"no remote cache is set up",
            format!("Add one with axle link, or set {}.", settings::REMOTE_URL),
        )
    })?;
    let url = remote::key(&settings.url.value);
    let which = older_than.map_or_else(
        || "every entry".to_owned(),
        |age| format!("the entries older than {}", ago_limit(age)),
    );
    let what = format!(
        "{which} of the team {} from the remote cache at {url}",
        settings.team
    );
    if !yes {
        if !ask::interactive() {
            return Err(Failed::new(
                "confirmation-needed",
                &format!("there's no terminal to ask whether to remove {what}"),
                "Add --yes to remove them without asking.",
            ));
        }
        if ask::confirm(&format!("Remove {what}?"), false) != Some(true) {
            return Ok("Nothing was removed.".to_owned());
        }
    }
    let removed = remote::clean(&settings, older_than)?;
    Ok(format!(
        "Removed {} from the remote cache at {url}, {}.",
        entries(removed.entries),
        size(removed.bytes)
    ))
}

fn entries(count: usize) -> String {
    match count {
        1 => "1 entry".to_owned(),
        count => format!("{count} entries"),
    }
}

pub(crate) fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    let mut tenths = bytes / 100;
    let mut unit = 0;
    while tenths >= 10_000 && unit < UNITS.len() - 1 {
        tenths /= 1000;
        unit += 1;
    }
    format!("{}.{} {}", tenths / 10, tenths % 10, UNITS[unit])
}

pub(crate) fn ago(time: Duration) -> String {
    let seconds = time.as_secs();
    let (count, unit) = match seconds {
        0..60 => return "just now".to_owned(),
        60..3600 => (seconds / 60, "minute"),
        3600..86_400 => (seconds / 3600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    format!(
        "{} ago",
        counted(usize::try_from(count).unwrap_or(usize::MAX), unit)
    )
}

fn ago_limit(age: Duration) -> String {
    let hours = age.as_secs() / 3600;
    if hours.is_multiple_of(24) {
        counted(usize::try_from(hours / 24).unwrap_or(usize::MAX), "day")
    } else {
        counted(usize::try_from(hours).unwrap_or(usize::MAX), "hour")
    }
}
