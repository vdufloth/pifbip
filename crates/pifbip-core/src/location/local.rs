//! [`Store`] over the local filesystem, reusing the original `files` helpers.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::Store;
use super::shell::part_path;
use crate::files::{collect_files, move_file};

/// The local disk. Stateless; every instance is the same store.
pub struct LocalStore;

impl Store for LocalStore {
    fn store_id(&self) -> String {
        "local".to_string()
    }

    fn display(&self, path: &Path) -> String {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return path.display().to_string();
        };
        match path.strip_prefix(&home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        }
    }

    fn list_files(&self, root: &Path, depth: u16) -> io::Result<Vec<PathBuf>> {
        Ok(collect_files(root, depth))
    }

    fn list_subdirs(&self, dir: &Path) -> io::Result<Vec<String>> {
        let names = fs::read_dir(dir)?
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.'))
            .collect();
        Ok(names)
    }

    fn exists(&self, path: &Path) -> io::Result<bool> {
        path.try_exists()
    }

    fn is_dir(&self, path: &Path) -> io::Result<bool> {
        Ok(path.is_dir())
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        fs::create_dir_all(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        // move_file falls back to copy+delete across devices (EXDEV).
        move_file(from, to)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    fn file_size(&self, path: &Path) -> io::Result<u64> {
        Ok(fs::metadata(path)?.len())
    }

    fn fetch_local(&self, path: &Path) -> io::Result<PathBuf> {
        Ok(path.to_path_buf())
    }

    /// Copy beside the final name, then rename, so an interrupted copy never
    /// leaves a truncated file under the real name.
    fn upload(&self, local: &Path, dest: &Path) -> io::Result<()> {
        let part = part_path(dest);
        if let Err(e) = fs::copy(local, &part) {
            let _ = fs::remove_file(&part);
            return Err(e);
        }
        fs::rename(&part, dest)
    }
}
