use std::env;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use axle_cache::{Keys, Limits, Mode};
use axle_config::{
    Access, Age, CacheMode, CheckInputs, CheckInputsWith, Concurrency, Config, Continue, EnvMode,
    LogOrder, OutputLogs, Run, Size, Source, Sourced, Timeout, Ui,
};
use axle_engine::Failed;
use axle_engine::caching::{RemoteSettings, Settings};
use axle_engine::remote;
use axle_task_graph::Shard;
use clap::ValueEnum;

use crate::arguments::{self, Caching, RunOptions};

pub(crate) const REMOTE_URL: &str = "AXLE_REMOTE_CACHE_URL";
pub(crate) const REMOTE_TOKEN: &str = "AXLE_REMOTE_CACHE_TOKEN";
pub(crate) const REMOTE_TEAM: &str = "AXLE_REMOTE_CACHE_TEAM";
const SIGNATURE_KEY: &str = "AXLE_REMOTE_CACHE_SIGNATURE_KEY";
const ENCRYPTION_KEY: &str = "AXLE_REMOTE_CACHE_ENCRYPTION_KEY";
pub(crate) const REPORTS: &str = "AXLE_REMOTE_CACHE_REPORTS";
const LOGS: &str = "AXLE_REMOTE_CACHE_LOGS";

#[derive(Debug)]
pub(crate) struct Chosen {
    pub(crate) concurrency: NonZeroUsize,
    pub(crate) continue_mode: Continue,
    pub(crate) log_order: LogOrder,
    pub(crate) output_logs: OutputLogs,
    pub(crate) check_inputs: CheckInputs,
    pub(crate) check_inputs_with: CheckInputsWith,
    pub(crate) ui: Ui,
    pub(crate) log_file: Option<PathBuf>,
    pub(crate) caching: Settings,
    pub(crate) reports: Option<RemoteSettings>,
    pub(crate) logs: bool,
}

#[derive(Debug)]
pub(crate) struct CacheFolder {
    pub(crate) folder: Sourced<PathBuf>,
    pub(crate) age: Sourced<Age>,
    pub(crate) size: Sourced<Size>,
}

pub(crate) fn variable(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}

pub(crate) fn in_ci() -> bool {
    env::var_os("CI").is_some_and(|value| on(&value.to_string_lossy()))
}

fn on(value: &str) -> bool {
    !value.is_empty() && value != "0" && !value.eq_ignore_ascii_case("false")
}

fn pick<T: Clone>(
    flag: Option<T>,
    setting: &'static str,
    name: &'static str,
    parse: impl Fn(&str) -> Option<T>,
    allowed: &str,
    file: Option<&Sourced<T>>,
) -> Result<Option<Sourced<T>>, Failed> {
    if let Some(value) = flag {
        return Ok(Some(Sourced::new(value, Source::Flag(setting))));
    }
    if let Some(text) = variable(name) {
        return parse(&text)
            .map(|value| Some(Sourced::new(value, Source::Variable(name))))
            .ok_or_else(|| {
                Failed::new(
                    "invalid-value",
                    &format!("'{text}' in {name} isn't a value for {setting}"),
                    format!("Use {allowed}."),
                )
            });
    }
    Ok(file.cloned())
}

fn named<T: ValueEnum + Clone>(
    flag: Option<T>,
    flag_name: &'static str,
    name: &'static str,
    file: Option<&Sourced<T>>,
) -> Result<Option<Sourced<T>>, Failed> {
    let allowed: Vec<String> = T::value_variants()
        .iter()
        .filter_map(ValueEnum::to_possible_value)
        .map(|value| value.get_name().to_owned())
        .collect();
    pick(
        flag,
        flag_name,
        name,
        |text| T::from_str(text, true).ok(),
        &format!("one of: {}", allowed.join(", ")),
        file,
    )
}

const fn mode(access: Access, force: bool) -> Mode {
    Mode {
        read: access.read && !force,
        write: access.write,
    }
}

fn key(on: Option<&Sourced<bool>>, name: &'static str) -> Result<Option<String>, Failed> {
    if !on.is_some_and(|found| found.value) {
        return Ok(None);
    }
    variable(name).map(Some).ok_or_else(|| {
        Failed::new(
            "remote-cache-key-missing",
            &format!("[cache.remote] in axle.toml asks for a key, and {name} isn't set"),
            format!(
                "Set {name} to the team's secret, at least {} characters long.",
                axle_cache::KEY_LENGTH
            ),
        )
    })
}

fn remote(config: &Config, access: Access, force: bool) -> Result<Option<RemoteSettings>, Failed> {
    let Some(mut settings) = place(config, mode(access, force))? else {
        return Ok(None);
    };
    let found = &config.cache.remote;
    let signature = key(found.signature.as_ref(), SIGNATURE_KEY)?;
    let encryption = key(found.encryption.as_ref(), ENCRYPTION_KEY)?;
    settings.keys = Keys::new(signature.as_deref(), encryption.as_deref()).map_err(|error| {
        Failed::new(
            "remote-cache-key-too-short",
            &format!("the remote cache can't be used: {error}"),
            format!(
                "Use a secret of at least {} characters.",
                axle_cache::KEY_LENGTH
            ),
        )
    })?;
    Ok(Some(settings))
}

fn exchanged(url: &str, team: &str, timeout: Duration) -> Option<String> {
    static EXCHANGED: OnceLock<Option<String>> = OnceLock::new();
    if remote::kind(url) != remote::Kind::Server {
        return None;
    }
    EXCHANGED
        .get_or_init(|| {
            let identity = axle_cache::identity(url.trim_end_matches('/'), variable, timeout)?;
            axle_cache::Http::new(url, team, None, timeout).exchanged(&identity)
        })
        .clone()
}

pub(crate) fn place(config: &Config, mode: Mode) -> Result<Option<RemoteSettings>, Failed> {
    let found = &config.cache.remote;
    let url = match variable(REMOTE_URL) {
        Some(url) => Sourced::new(url, Source::Variable(REMOTE_URL)),
        None => match &found.url {
            Some(url) => url.clone(),
            None => return Ok(None),
        },
    };
    let team = team(None, found.team.as_ref().map(|team| team.value.clone()))?;
    let timeout = timeout(found.timeout.as_ref())?;
    let token = variable(REMOTE_TOKEN)
        .or_else(|| {
            remote::Saved::new(variable)
                .ok()
                .and_then(|saved| saved.token(&url.value))
        })
        .or_else(|| exchanged(&url.value, &team, timeout));
    Ok(Some(RemoteSettings {
        url,
        team,
        mode,
        token,
        keys: Keys::default(),
        timeout,
    }))
}

fn logs(config: &Config) -> bool {
    variable(LOGS).map_or_else(
        || {
            config
                .cache
                .remote
                .logs
                .as_ref()
                .is_some_and(|logs| logs.value)
        },
        |value| on(&value),
    )
}

fn reports(config: &Config) -> Result<Option<RemoteSettings>, Failed> {
    let wanted = variable(REPORTS).map_or_else(
        || {
            config
                .cache
                .remote
                .reports
                .as_ref()
                .is_some_and(|reports| reports.value)
        },
        |value| on(&value),
    );
    if !wanted {
        return Ok(None);
    }
    let mode = Mode {
        read: false,
        write: true,
    };
    Ok(place(config, mode)?.filter(|found| remote::kind(&found.url.value) == remote::Kind::Server))
}

pub(crate) fn timeout(configured: Option<&Sourced<Timeout>>) -> Result<Duration, Failed> {
    Ok(pick(
        None,
        "cache.remote.timeout",
        "AXLE_REMOTE_CACHE_TIMEOUT",
        Timeout::parse,
        "a number of seconds or minutes above zero, such as 30s or 2m",
        configured,
    )?
    .map_or(axle_cache::TIMEOUT, |found| found.value.0))
}

pub(crate) fn caching(caching: &Caching, config: &Config) -> Result<Settings, Failed> {
    let chosen = pick(
        caching.cache,
        "--cache",
        "AXLE_CACHE",
        CacheMode::parse,
        arguments::CACHE_VALUES,
        config.cache.mode.as_ref(),
    )?
    .map_or(CacheMode::DEFAULT, |found| found.value);
    let strict = named(
        caching.env_mode,
        "--env-mode",
        "AXLE_ENV_MODE",
        config.run.env_mode.as_ref(),
    )?
    .is_none_or(|found| found.value == EnvMode::Strict);
    let folder = cache_folder(config)?;
    Ok(Settings {
        mode: mode(chosen.local, caching.force),
        remote: remote(config, chosen.remote, caching.force)?,
        strict,
        limits: Limits {
            age: folder
                .as_ref()
                .map_or_else(|| Limits::default().age, |found| found.age.value.0),
            size: folder
                .as_ref()
                .map_or_else(|| Limits::default().size, |found| found.size.value.0),
        },
        folder: folder.map(|found| found.folder),
        footprints: None,
    })
}

pub(crate) const SHARD: &str = "AXLE_SHARD";

pub(crate) fn shard(flag: Option<Shard>) -> Result<Option<Shard>, Failed> {
    Ok(pick(
        flag,
        "--shard",
        SHARD,
        Shard::parse,
        "the shard's number and how many there are, such as 2/4, with the number from 1 up to the count",
        None,
    )?
    .map(|found| found.value))
}

pub(crate) fn run(options: &RunOptions, config: &Config) -> Result<Chosen, Failed> {
    let run = &config.run;
    let concurrency = pick(
        options.concurrency,
        "--concurrency",
        "AXLE_CONCURRENCY",
        Concurrency::parse,
        arguments::CONCURRENCY_VALUES,
        run.concurrency.as_ref(),
    )?
    .map_or_else(arguments::cores, |found| {
        found.value.tasks(arguments::cores())
    });
    let continue_mode = named(
        options.continue_mode,
        "--continue",
        "AXLE_CONTINUE",
        run.r#continue.as_ref(),
    )?
    .map_or(Continue::Never, |found| found.value);
    let log_order = named(
        options.log_order,
        "--log-order",
        "AXLE_LOG_ORDER",
        run.log_order.as_ref(),
    )?
    .map_or_else(
        || {
            if in_ci() {
                LogOrder::Grouped
            } else {
                LogOrder::Stream
            }
        },
        |found| found.value,
    );
    let output_logs = named(
        options.output_logs,
        "--output-logs",
        "AXLE_OUTPUT_LOGS",
        run.output_logs.as_ref(),
    )?
    .map_or(OutputLogs::Full, |found| found.value);
    let (check_inputs, check_inputs_with) = input_checks(options, run)?;
    let ui =
        named(options.ui, "--ui", "AXLE_UI", run.ui.as_ref())?.map_or(Ui::Tui, |found| found.value);
    let log_file = pick(
        options.log_file.clone(),
        "--log-file",
        "AXLE_LOG_FILE",
        |text| Some(PathBuf::from(text)),
        "a file name",
        run.log_file.as_ref(),
    )?
    .map(|found| found.value);
    Ok(Chosen {
        concurrency,
        continue_mode,
        log_order,
        output_logs,
        check_inputs,
        check_inputs_with,
        ui,
        log_file,
        caching: caching(&options.caching, config)?,
        reports: reports(config)?,
        logs: logs(config),
    })
}

fn input_checks(options: &RunOptions, run: &Run) -> Result<(CheckInputs, CheckInputsWith), Failed> {
    let check_inputs = named(
        options.check_inputs,
        "--check-inputs",
        "AXLE_CHECK_INPUTS",
        run.check_inputs.as_ref(),
    )?
    .map_or(CheckInputs::Off, |found| found.value);
    let check_inputs_with = named(
        options.check_inputs_with,
        "--check-inputs-with",
        "AXLE_CHECK_INPUTS_WITH",
        run.check_inputs_with.as_ref(),
    )?
    .map_or(
        if cfg!(target_os = "linux") {
            CheckInputsWith::Tracing
        } else {
            CheckInputsWith::Sandbox
        },
        |found| found.value,
    );
    if check_inputs != CheckInputs::Off
        && check_inputs_with == CheckInputsWith::Tracing
        && !cfg!(target_os = "linux")
    {
        let system = if cfg!(target_os = "macos") {
            "macOS"
        } else {
            "Windows"
        };
        return Err(Failed::new(
            "check-inputs-needs-linux",
            &format!("tracing the files tasks read only works on Linux, not on {system}"),
            "Check inputs with sandbox instead, which works on every system, or trace them on Linux, for example in CI or WSL.",
        ));
    }
    Ok((check_inputs, check_inputs_with))
}

pub(crate) fn cache_folder(config: &Config) -> Result<Option<CacheFolder>, Failed> {
    let folder = match (variable("AXLE_CACHE_DIR"), &config.cache.dir) {
        (Some(folder), _) => Some(Sourced::new(
            PathBuf::from(folder),
            Source::Variable("AXLE_CACHE_DIR"),
        )),
        (None, Some(found)) => Some(found.clone()),
        (None, None) => {
            axle_cache::folder(variable).map(|folder| Sourced::new(folder, Source::Default))
        }
    };
    let Some(folder) = folder else {
        return Ok(None);
    };
    let defaults = Limits::default();
    let age = pick(
        None,
        "cache.maxAge",
        "AXLE_CACHE_MAX_AGE",
        Age::parse,
        arguments::AGE_VALUES,
        config.cache.max_age.as_ref(),
    )?
    .unwrap_or_else(|| Sourced::new(Age(defaults.age), Source::Default));
    let size = pick(
        None,
        "cache.maxSize",
        "AXLE_CACHE_MAX_SIZE",
        Size::parse,
        "a size such as 500MB or 10GB",
        config.cache.max_size.as_ref(),
    )?
    .unwrap_or_else(|| Sourced::new(Size(defaults.size), Source::Default));
    Ok(Some(CacheFolder { folder, age, size }))
}

pub(crate) fn team(given: Option<String>, configured: Option<String>) -> Result<String, Failed> {
    let team = given
        .or_else(|| variable(REMOTE_TEAM))
        .or(configured)
        .unwrap_or_else(|| axle_cache::DEFAULT_TEAM.to_owned());
    if axle_cache::valid_team(&team) {
        Ok(team)
    } else {
        Err(remote::invalid_team(&team))
    }
}

#[cfg(test)]
mod tests {
    use super::on;

    #[test]
    fn counts_ci_as_unset_when_it_is_empty_zero_or_false() {
        for value in ["", "0", "false", "FALSE", "False"] {
            assert!(!on(value), "{value}");
        }
        for value in ["1", "true", "yes", "woodpecker"] {
            assert!(on(value), "{value}");
        }
    }
}
