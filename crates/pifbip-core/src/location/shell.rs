//! POSIX shell command builders for remote stores.
//!
//! Every remote operation is one `sh` command line run over an SSH
//! ControlMaster connection, so these builders are pure string functions and
//! all quoting lives in one place ([`quote`]). Commands only use POSIX
//! utilities plus `find -maxdepth`/`-print0`, which GNU, BSD and BusyBox share.

use std::path::{Path, PathBuf};

/// Single-quote `value` for a POSIX shell, so spaces, `$`, globs and quotes
/// are passed through literally.
///
/// ```
/// # use std::path::Path;
/// use pifbip_core::location::shell::quote;
/// assert_eq!(quote(Path::new("it's")), r"'it'\''s'");
/// ```
pub fn quote(value: &Path) -> String {
    let raw = value.to_string_lossy();
    format!("'{}'", raw.replace('\'', r"'\''"))
}

/// List regular files under `root` up to `depth` subfolder levels, skipping
/// hidden entries (mirrors the local `collect_files` rules).
pub fn list_files_cmd(root: &Path, depth: u16) -> String {
    format!(
        "cd -- {} && find . -mindepth 1 -maxdepth {} -name '.*' -prune -o -type f -print0",
        quote(root),
        u32::from(depth) + 1
    )
}

/// List non-hidden immediate subfolders of `dir`.
pub fn list_subdirs_cmd(dir: &Path) -> String {
    format!(
        "cd -- {} && find . -mindepth 1 -maxdepth 1 -type d ! -name '.*' -print0",
        quote(dir)
    )
}

/// `test` probe; exit status 0 = true, 1 = false.
pub fn test_cmd(flag: char, path: &Path) -> String {
    format!("test -{flag} {}", quote(path))
}

pub fn mkdir_cmd(path: &Path) -> String {
    format!("mkdir -p -- {}", quote(path))
}

pub fn rename_cmd(from: &Path, to: &Path) -> String {
    format!("mv -- {} {}", quote(from), quote(to))
}

pub fn remove_cmd(path: &Path) -> String {
    format!("rm -f -- {}", quote(path))
}

/// `rmdir` refuses non-empty folders, which is exactly the safety wanted.
pub fn rmdir_cmd(path: &Path) -> String {
    format!("rmdir -- {}", quote(path))
}

pub fn size_cmd(path: &Path) -> String {
    format!("wc -c < {}", quote(path))
}

pub fn read_cmd(path: &Path) -> String {
    format!("cat -- {}", quote(path))
}

/// Write stdin to a `.part` sibling, then rename it into place, so an
/// interrupted upload never leaves a truncated file under the real name.
pub fn write_cmd(path: &Path) -> String {
    let part = part_path(path);
    format!(
        "cat > {} && mv -- {} {}",
        quote(&part),
        quote(&part),
        quote(path)
    )
}

/// Temporary sibling used while a file is being written.
pub fn part_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".pifbip-part");
    path.with_file_name(name)
}

/// Parse NUL-separated `find` output of `./`-relative paths into paths under
/// `base`, sorted to match the local listing order.
pub fn parse_find_output(stdout: &[u8], base: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = stdout
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
        .map(|entry| base.join(path_from_bytes(entry.strip_prefix(b"./").unwrap_or(entry))))
        .collect();
    paths.sort();
    paths
}

/// Remote names are raw bytes; keep them exact on Unix so files whose names
/// are not UTF-8 can still be moved (a lossy copy would name a missing file).
#[cfg(unix)]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_escapes_single_quotes_and_keeps_specials_literal() {
        assert_eq!(quote(Path::new("a b$c*")), "'a b$c*'");
        assert_eq!(quote(Path::new("it's")), r"'it'\''s'");
    }

    #[test]
    fn list_files_cmd_uses_depth_plus_one() {
        let cmd = list_files_cmd(Path::new("/srv/in"), 0);
        assert_eq!(
            cmd,
            "cd -- '/srv/in' && find . -mindepth 1 -maxdepth 1 -name '.*' -prune -o -type f -print0"
        );
        assert!(list_files_cmd(Path::new("x"), 2).contains("-maxdepth 3"));
    }

    #[test]
    fn write_cmd_goes_through_part_file() {
        let cmd = write_cmd(Path::new("/d/a.jpg"));
        assert_eq!(
            cmd,
            "cat > '/d/a.jpg.pifbip-part' && mv -- '/d/a.jpg.pifbip-part' '/d/a.jpg'"
        );
    }

    #[test]
    fn parse_find_output_strips_prefix_and_sorts() {
        let out = b"./b.txt\0./sub/a.txt\0./a.txt\0";
        let parsed = parse_find_output(out, Path::new("/r"));
        let expected: Vec<PathBuf> = ["/r/a.txt", "/r/b.txt", "/r/sub/a.txt"]
            .iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(parsed, expected);
    }

    #[test]
    fn rmdir_cmd_quotes_and_ends_options() {
        assert_eq!(rmdir_cmd(Path::new("/d/my pics")), "rmdir -- '/d/my pics'");
    }

    #[test]
    fn parse_find_output_handles_empty() {
        assert!(parse_find_output(b"", Path::new("/r")).is_empty());
    }
}
