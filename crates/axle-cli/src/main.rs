mod add;
mod affected;
mod agent;
mod arguments;
mod boundaries;
mod builds;
mod cache;
mod create;
mod daemon;
mod docs;
mod footprints;
mod generate;
mod graph;
#[cfg(windows)]
mod handles;
mod import;
mod info;
mod init;
mod list;
mod lsp;
mod mcp;
mod migrate;
mod miss;
mod origin;
mod output;
mod page;
mod plugins;
mod proxy;
mod prune;
mod release;
mod remote;
mod report;
mod repository;
mod run;
mod runner;
mod settings;
mod setup;
mod show;
mod sync;
mod telemetry;
mod watch;

use std::process::ExitCode;

use clap::{CommandFactory, Parser};

use arguments::{Arguments, Command, Setup, Why};

const FORMAT_VERSION: u32 = 1;

fn main() -> ExitCode {
    #[cfg(windows)]
    handles::keep_from_tasks();
    let arguments = match Arguments::try_parse() {
        Ok(arguments) => arguments,
        Err(error) => return arguments::report(&error),
    };
    if arguments.version {
        axle_ui::line(concat!("axle ", env!("CARGO_PKG_VERSION")));
        return ExitCode::SUCCESS;
    }
    match arguments.command {
        Some(Command::List(options)) => list::run(&options),
        Some(Command::Run(options)) => run::run(&options),
        Some(Command::Exec(options)) if options.watch => watch::run(&options.into()),
        Some(Command::Exec(options)) => run::run(&options.into()),
        Some(Command::Watch(options)) => watch::run(&options.into()),
        Some(Command::Graph(options)) => graph::run(&options),
        Some(Command::Affected {
            json,
            files: true,
            task,
            compare,
            ..
        }) => affected::files(json, &task, &compare),
        Some(Command::Affected {
            json,
            exit_code,
            compare,
            ..
        }) => affected::run(json, exit_code.as_deref(), &compare),
        Some(Command::Show { package, json }) => show::run(&package, json),
        Some(Command::Why {
            question: Some(Why::Affected { target, compare }),
        }) => affected::why(&target, &compare),
        Some(Command::Why {
            question: Some(Why::Miss { task }),
        }) => miss::why(&task),
        Some(Command::Why { question: None }) => help("why"),
        Some(Command::Cache {
            action: Some(action),
        }) => cache::run(&action),
        Some(Command::Cache { action: None }) => help("cache"),
        Some(Command::Init { force, dry_run }) => init::run(force, dry_run),
        Some(Command::Create(options)) => create::run(&options),
        Some(Command::Generate(options)) => generate::run(&options),
        Some(Command::Boundaries(options)) => boundaries::run(&options),
        Some(Command::Release(options)) => release::run(&options),
        Some(Command::Prune {
            packages,
            out,
            docker,
            production,
        }) => prune::run(&packages, &out, docker, production),
        Some(Command::Import {
            repository,
            folder,
            branch,
        }) => import::run(&repository, &folder, branch.as_deref()),
        Some(Command::Migrate {
            check,
            dry_run,
            upgrade,
        }) => migrate::run(check, dry_run, upgrade),
        Some(Command::Sync { check, dry_run }) => sync::run(check, dry_run),
        Some(Command::Lsp) => lsp::run(),
        Some(Command::Daemon) => daemon::run(),
        Some(Command::Mcp) => mcp::run(),
        Some(Command::Setup {
            what: Some(Setup::Agents { agent, dry_run }),
        }) => setup::agents(agent, dry_run),
        Some(Command::Setup { what: None }) => help("setup"),
        Some(Command::Add { plugins, name }) => add::run(&plugins, name.as_deref()),
        Some(Command::Plugins { json }) => plugins::run(json),
        Some(Command::Login { url, team }) => remote::run_login(url, team),
        Some(Command::Logout { url }) => remote::run_logout(url),
        Some(Command::Link { url, team, reports }) => {
            remote::run_link(&url, team.as_deref(), reports)
        }
        Some(Command::Unlink) => remote::run_unlink(),
        Some(Command::Agent(options)) => agent::run(&options),
        Some(Command::Runner(options)) => runner::run(&options),
        Some(Command::Docs { search, json }) => docs::run(&search, json),
        Some(Command::Info { json }) => info::run(json),
        Some(Command::Completion { shell }) => {
            clap_complete::generate(
                shell,
                &mut Arguments::command(),
                "axle",
                &mut std::io::stdout(),
            );
            ExitCode::SUCCESS
        }
        None if axle_ui::ask::interactive() && repository::found().is_err() => {
            create::run(&arguments::CreateOptions::default())
        }
        None => {
            let _ = Arguments::command().print_help();
            ExitCode::SUCCESS
        }
    }
}

fn help(name: &str) -> ExitCode {
    let mut command = Arguments::command();
    command.build();
    if let Some(subcommand) = command.find_subcommand_mut(name) {
        let _ = subcommand.print_help();
    }
    ExitCode::SUCCESS
}
