use std::io;
use std::process::ExitCode;

use axle_config::Config;
use axle_engine::Failed;
use axle_engine::caching;
use axle_repository::Workspace;
use axle_task_graph::Request;
use serde_json::Value;

use crate::arguments::RunOptions;
use crate::repository::Plugins;
use crate::{list, repository, run, settings};

struct Answers {
    loaded: Option<(Workspace, Config)>,
}

impl Answers {
    fn loaded(&mut self) -> Result<&(Workspace, Config), Failed> {
        let loaded = if let Some(loaded) = self.loaded.take() {
            loaded
        } else {
            load()?
        };
        Ok(self.loaded.insert(loaded))
    }
}

impl axle_daemon::Answers for Answers {
    fn list(&mut self) -> Result<Value, Failed> {
        let (workspace, config) = self.loaded()?;
        Ok(list::listing(
            workspace,
            config,
            &vec![true; workspace.packages.len()],
        ))
    }

    fn rehearse(&mut self, tasks: &[String]) -> Result<Value, Failed> {
        let (workspace, config) = self.loaded()?;
        let options = RunOptions::of(tasks.to_vec());
        let request = Request {
            tasks: options.tasks.clone(),
            ..Request::default()
        };
        let plan = axle_task_graph::plan(workspace, config, &request).map_err(Failed::from)?;
        let chosen = settings::run(&options, config)?;
        let prepared = caching::prepare(workspace, config, &plan, &request, &[], &chosen.caching)?;
        Ok(run::rehearsal(
            workspace,
            &plan,
            &[],
            chosen.concurrency,
            &prepared,
        ))
    }

    fn changed(&mut self, _files: &[String]) {
        self.loaded = None;
    }
}

pub(crate) fn run() -> ExitCode {
    match serve() {
        Ok(()) => ExitCode::SUCCESS,
        Err(failed) => {
            axle_ui::error(&failed.message, &failed.hint);
            ExitCode::FAILURE
        }
    }
}

fn load() -> Result<(Workspace, Config), Failed> {
    let (workspace, config, notices) = repository::loaded(Plugins::Optional)?;
    for notice in &notices {
        axle_ui::warning(&notice.message, &notice.hint);
    }
    Ok((workspace, config))
}

fn serve() -> Result<(), Failed> {
    let (root, ignore, loaded) = match load() {
        Ok((workspace, config)) => (
            workspace.root.clone(),
            config.watch.ignore.clone(),
            Some((workspace, config)),
        ),
        Err(_) => (
            repository::found().map_err(Failed::from)?.root,
            Vec::new(),
            None,
        ),
    };
    let mut answers = Answers { loaded };
    axle_daemon::serve(
        &root,
        &ignore,
        io::stdin().lock(),
        io::stdout(),
        &mut answers,
    )
}
