use axle_config::Config;
use axle_engine::Failed;
pub(crate) use axle_engine::repository::Plugins;
use axle_repository::{Error, Workspace};
use axle_run::Notice;

pub(crate) fn found() -> Result<Workspace, Error> {
    let start = std::env::current_dir().map_err(|error| Error::Read {
        file: None,
        reason: error.to_string(),
    })?;
    axle_repository::discover(&start)
}

pub(crate) fn discover() -> Result<Workspace, Error> {
    let workspace = found()?;
    for warning in &workspace.warnings {
        axle_ui::warning(&warning.to_string(), warning.hint());
    }
    Ok(workspace)
}

pub(crate) fn configured(plugins: Plugins) -> Result<(Workspace, Config), Failed> {
    let mut workspace = discover().map_err(Failed::from)?;
    let config = settings(&mut workspace, plugins)?;
    Ok((workspace, config))
}

pub(crate) fn settings(workspace: &mut Workspace, plugins: Plugins) -> Result<Config, Failed> {
    let config = axle_engine::repository::configure(workspace, plugins)?;
    for warning in &config.warnings {
        axle_ui::warning(&warning.to_string(), warning.hint());
    }
    Ok(config)
}

pub(crate) fn plugins(affected: bool) -> Plugins {
    if affected {
        Plugins::Required
    } else {
        Plugins::Optional
    }
}

pub(crate) fn loaded(plugins: Plugins) -> Result<(Workspace, Config, Vec<Notice>), Failed> {
    let mut workspace = found().map_err(Failed::from)?;
    let config = axle_engine::repository::configure(&mut workspace, plugins)?;
    let mut notices: Vec<Notice> = workspace
        .warnings
        .iter()
        .map(|warning| Notice::new(warning.code(), warning, warning.hint()))
        .collect();
    notices.extend(
        config
            .warnings
            .iter()
            .map(|warning| Notice::new(warning.code(), warning, warning.hint())),
    );
    Ok((workspace, config, notices))
}
