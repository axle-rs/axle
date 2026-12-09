use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{env, fs, process};

static CREATED: AtomicUsize = AtomicUsize::new(0);

pub(crate) struct Repository(PathBuf);

impl Repository {
    pub(crate) fn new(files: &[(&str, &str)]) -> Self {
        let path = env::temp_dir().join(format!(
            "axle-plugin-cargo-{}-{}",
            process::id(),
            CREATED.fetch_add(1, Ordering::Relaxed)
        ));
        let repository = Self(path);
        repository.write(files);
        repository
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn write(&self, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
            fs::write(path, text).expect("the file is written");
        }
    }

    pub(crate) fn git(&self, arguments: &[&str]) {
        let status = Command::new("git")
            .args(arguments)
            .current_dir(&self.0)
            .status()
            .expect("git runs");
        assert!(status.success(), "git {arguments:?} failed");
    }
}

impl Drop for Repository {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
