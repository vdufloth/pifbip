//! Named fakes shared by unit tests across modules.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::location::{LocalStore, Store};

/// A "remote" store backed by a local folder but with its own identity, so
/// [`crate::location::transfer`] takes the cross-store copy/verify/delete path.
pub struct FakeRemoteStore {
    /// Bytes to drop from every upload, to simulate a truncated copy.
    pub truncate_uploads_by: u64,
    /// Make `create_dir_all` stop with an error after creating only the
    /// first missing level, like an invalid name deeper in the path.
    pub fail_nested_mkdir: bool,
}

impl FakeRemoteStore {
    pub fn healthy() -> Self {
        Self {
            truncate_uploads_by: 0,
            fail_nested_mkdir: false,
        }
    }
}

impl Store for FakeRemoteStore {
    fn store_id(&self) -> String {
        "fake:remote".into()
    }
    fn display(&self, path: &Path) -> String {
        format!("fake:{}", path.display())
    }
    fn list_files(&self, root: &Path, depth: u16) -> io::Result<Vec<PathBuf>> {
        LocalStore.list_files(root, depth)
    }
    fn list_subdirs(&self, dir: &Path) -> io::Result<Vec<String>> {
        LocalStore.list_subdirs(dir)
    }
    fn exists(&self, path: &Path) -> io::Result<bool> {
        LocalStore.exists(path)
    }
    fn is_dir(&self, path: &Path) -> io::Result<bool> {
        LocalStore.is_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        if !self.fail_nested_mkdir {
            return LocalStore.create_dir_all(path);
        }
        let first_missing = path.ancestors().filter(|p| !p.exists()).last();
        if let Some(level) = first_missing.filter(|level| *level != path) {
            fs::create_dir(level)?;
        }
        Err(io::Error::other(format!(
            "cannot create {}",
            path.display()
        )))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        LocalStore.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        LocalStore.remove_file(path)
    }
    fn remove_empty_dir(&self, path: &Path) -> io::Result<()> {
        LocalStore.remove_empty_dir(path)
    }
    fn file_size(&self, path: &Path) -> io::Result<u64> {
        LocalStore.file_size(path)
    }
    fn fetch_local(&self, path: &Path) -> io::Result<PathBuf> {
        LocalStore.fetch_local(path)
    }
    fn upload(&self, local: &Path, dest: &Path) -> io::Result<()> {
        let bytes = fs::read(local)?;
        let keep = bytes
            .len()
            .saturating_sub(self.truncate_uploads_by as usize);
        fs::write(dest, &bytes[..keep])
    }
}
