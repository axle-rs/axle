pub mod add;
pub mod agents;
pub mod app;
pub mod boundaries;
pub mod caching;
pub mod catalog;
pub mod checking;
pub mod compare;
pub mod create;
pub mod edits;
pub mod finish;
pub mod footprints;
pub mod generate;
pub mod hooks;
pub mod impact;
pub mod import;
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

mod ci;
mod commands;
mod failed;
mod git;
mod http;
mod imports;
mod npmrc;

pub use failed::Failed;

const PACKAGE: &str = "@axle-rs/axle";
const YARN_LOCK: &str = "yarn.lock";

fn yarn_classic(root: &std::path::Path) -> bool {
    std::fs::read_to_string(root.join(YARN_LOCK))
        .is_ok_and(|lockfile| axle_lockfiles::yarn_classic(&lockfile))
}

fn installs_axle(workspace: &axle_repository::Workspace) -> bool {
    workspace
        .root_ranges
        .iter()
        .any(|(name, _)| name == PACKAGE)
}
