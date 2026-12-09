pub mod add;
pub mod agents;
pub mod app;
pub mod boundaries;
pub mod caching;
pub mod catalog;
pub mod checking;
mod ci;
pub mod compare;
pub mod create;
pub mod edits;
pub mod finish;
pub mod generate;
pub mod hooks;
pub mod impact;
pub mod import;
mod imports;
pub mod init;
pub mod migrate;
pub mod plugins;
pub mod prune;
pub mod publish;
pub mod release;
pub mod relocate;
pub mod remote;
pub mod repository;
pub mod sync;
pub mod telemetry;
pub mod tooling;
pub mod watching;

mod commands;
mod failed;
mod git;
mod npmrc;

pub use failed::Failed;

const PACKAGE: &str = "@axle-rs/axle";

fn installs_axle(workspace: &axle_repository::Workspace) -> bool {
    workspace
        .root_ranges
        .iter()
        .any(|(name, _)| name == PACKAGE)
}
