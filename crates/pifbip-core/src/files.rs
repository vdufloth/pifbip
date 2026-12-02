use std::fs;
use std::io;
use std::path::{Path, PathBuf};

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
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(name: &str) -> Self {
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path =
                std::env::temp_dir().join(format!("pifbip-{name}-{}-{unique}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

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
        let tmp = TestDir::new("collect-files");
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
