//! Local file helpers: listing, moving, names, sizes and text heads.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// How much of a text file previews read.
pub const TEXT_HEAD_BYTES: u64 = 64 * 1024;

pub fn collect_files(origin: &Path, max_depth: u16) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_recursive(origin, max_depth, 0, &mut files);
    files.sort();
    files
}

fn collect_recursive(dir: &Path, max_depth: u16, current_depth: u16, result: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();

        if name_str.starts_with('.') {
            continue;
        }

        if path.is_file() {
            result.push(path);
        } else if path.is_dir() && current_depth < max_depth {
            collect_recursive(&path, max_depth, current_depth + 1, result);
        }
    }
}

pub fn move_file(src: &Path, dst: &Path) -> io::Result<()> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(e) => {
            // Cross-device move (EXDEV): fall back to copy + delete
            if e.kind() == io::ErrorKind::CrossesDevices {
                fs::copy(src, dst)?;
                fs::remove_file(src)?;
                Ok(())
            } else {
                Err(e)
            }
        }
    }
}

/// The last component of `path` as text, e.g. `a.jpg` for `/in/a.jpg`.
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The first [`TEXT_HEAD_BYTES`] of `path` as text (invalid UTF-8 replaced).
pub fn read_text_head(path: &Path) -> io::Result<String> {
    let mut buffer = Vec::new();
    fs::File::open(path)?
        .take(TEXT_HEAD_BYTES)
        .read_to_end(&mut buffer)?;
    Ok(String::from_utf8_lossy(&buffer).into_owned())
}

/// `<pid>-<n>`: unique per process and per call, for temp names that
/// parallel runs and path-keyed caches must never share.
pub(crate) fn unique_id() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

pub fn format_size(size: u64) -> String {
    let mut size = size as f64;
    for unit in &["B", "KB", "MB", "GB"] {
        if size < 1024.0 {
            if *unit == "B" {
                return format!("{} {}", size as u64, unit);
            }
            return format!("{:.1} {}", size, unit);
        }
        size /= 1024.0;
    }
    format!("{:.1} TB", size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn write_file(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"test").unwrap();
    }

    fn rel_paths(root: &Path, files: Vec<PathBuf>) -> Vec<String> {
        files
            .into_iter()
            .map(|p| {
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect()
    }

    #[test]
    fn collect_files_respects_depth_and_ignores_hidden_entries() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();

        write_file(&root.join("top.txt"));
        write_file(&root.join(".hidden.txt"));
        write_file(&root.join("sub/one.txt"));
        write_file(&root.join("sub/deeper/two.txt"));
        write_file(&root.join(".hidden-dir/secret.txt"));

        assert_eq!(rel_paths(root, collect_files(root, 0)), vec!["top.txt"]);
        assert_eq!(
            rel_paths(root, collect_files(root, 1)),
            vec!["sub/one.txt", "top.txt"]
        );
        assert_eq!(
            rel_paths(root, collect_files(root, 2)),
            vec!["sub/deeper/two.txt", "sub/one.txt", "top.txt"]
        );
    }
}
