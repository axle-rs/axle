use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Locked(PathBuf);

impl Locked {
    #[must_use]
    pub fn folder(path: &Path) -> Option<Self> {
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).expect("the folder locks");
        let locked = Self(path.to_path_buf());
        fs::read_dir(path).is_err().then_some(locked)
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}
