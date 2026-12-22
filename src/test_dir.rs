//! A temporary folder for each test.

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::{env, fs, process};

/// A new folder for one test. It's deleted at the end, even if the test fails.
pub struct TestDir(PathBuf);

impl TestDir {
    /// `name` keeps tests that run at the same time apart.
    pub fn new(name: &str) -> Self {
        let dir = env::temp_dir().join(format!("axon-{name}-test-{}", process::id()));
        fs::create_dir_all(&dir).unwrap();
        // On a Mac, the temporary folder is behind a link.
        TestDir(fs::canonicalize(dir).unwrap())
    }
}

impl Deref for TestDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
