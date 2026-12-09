use std::path::Path;
use std::process::Output;

use crate::failed::Failed;

pub(crate) fn git(root: &Path, arguments: &[&str]) -> Result<Output, Failed> {
    axle_scm::run(root, arguments).map_err(Failed::from)
}
