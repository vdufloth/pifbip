//! Home and XDG directory lookups shared by every crate, so `~` expansion and
//! `~` abbreviation (inverse operations) live side by side.

use std::path::{Path, PathBuf};

/// The home folder: `$HOME`, or `%USERPROFILE%` on Windows (which has no
/// `$HOME`).
pub fn home_dir() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from)
}

/// An XDG base directory: `$<var>`, else `$HOME/<fallback>`.
///
/// ```
/// let config = pifbip_core::paths::xdg_dir("XDG_CONFIG_HOME", ".config");
/// assert!(config.is_some() || std::env::var_os("HOME").is_none());
/// ```
pub fn xdg_dir(var: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join(fallback)))
}

/// Where per-user settings live: `$XDG_CONFIG_HOME` (else `~/.config`), or
/// `%APPDATA%` on Windows.
pub fn config_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(PathBuf::from);
    }
    xdg_dir("XDG_CONFIG_HOME", ".config")
}

/// Where disposable downloads live: `$XDG_CACHE_HOME` (else `~/.cache`), or
/// `%LOCALAPPDATA%` on Windows.
pub fn cache_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    }
    xdg_dir("XDG_CACHE_HOME", ".cache")
}

/// Expand a leading `~`, `~/` (or `~\` on Windows) to the home folder;
/// other input is unchanged.
pub fn expand_home(input: &str) -> PathBuf {
    let Some(home) = home_dir() else {
        return PathBuf::from(input);
    };
    if input == "~" {
        return home;
    }
    match strip_home_prefix(input) {
        Some(rest) => home.join(rest),
        None => PathBuf::from(input),
    }
}

/// The part after `~/`, or after `~\` on Windows.
fn strip_home_prefix(input: &str) -> Option<&str> {
    let rest = input.strip_prefix("~/");
    if cfg!(windows) {
        return rest.or_else(|| input.strip_prefix("~\\"));
    }
    rest
}

/// Abbreviate a path under the home folder with `~`, e.g. `~/Downloads`.
pub fn collapse_home(path: &Path) -> String {
    let Some(home) = home_dir() else {
        return path.display().to_string();
    };
    match path.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_and_collapse_are_inverse() {
        let Some(home) = home_dir() else { return };
        assert_eq!(expand_home("~/d"), home.join("d"));
        assert_eq!(collapse_home(&home.join("d")), "~/d");
        assert_eq!(collapse_home(&home), "~");
        assert_eq!(expand_home("/abs"), PathBuf::from("/abs"));
    }
}
