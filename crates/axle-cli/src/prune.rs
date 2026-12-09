use std::path::Path;
use std::process::ExitCode;

use axle_engine::Failed;
use axle_engine::prune::{self, Pruned};
use axle_ui::BOLD;

use crate::output::{self, counted};
use crate::repository::{self, Plugins};

pub(crate) fn run(packages: &[String], out: &Path, docker: bool, production: bool) -> ExitCode {
    output::finish(pruned(packages, out, docker, production), false)
}

fn pruned(
    packages: &[String],
    out: &Path,
    docker: bool,
    production: bool,
) -> Result<String, Failed> {
    let (workspace, _) = repository::configured(Plugins::Required)?;
    let Pruned { packages, files } = prune::prune(&workspace, packages, out, docker, production)?;
    let out = out.display();
    let files = counted(files, "file");
    let place = if docker {
        format!("{BOLD}{out}{BOLD:#}: what installing needs in json, and all {files} in full")
    } else {
        format!("{BOLD}{out}{BOLD:#}: {files}")
    };
    let without = if production {
        ", without devDependencies"
    } else {
        ""
    };
    Ok(format!(
        "Wrote {} into {place}{without}.",
        packages.join(", ")
    ))
}
