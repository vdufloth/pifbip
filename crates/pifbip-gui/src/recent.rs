//! Remembers the last origin/destination/depth between runs in
//! `$XDG_CONFIG_HOME/pifbip/recent.toml`, so the setup screen is pre-filled.

use std::io;
use std::path::{Path, PathBuf};

use pifbip_core::paths::config_dir;
use serde::{Deserialize, Serialize};

use crate::i18n::Lang;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    pub origin: String,
    pub destination: String,
    pub depth: u16,
    /// Files saved before languages existed have no `lang`: English.
    #[serde(default)]
    pub lang: Lang,
}

/// `recent.toml` in the user's settings folder: `$XDG_CONFIG_HOME/pifbip`
/// (else `~/.config/pifbip`), or `%APPDATA%\pifbip` on Windows.
pub fn default_path() -> Option<PathBuf> {
    let base = config_dir()?;
    Some(base.join("pifbip").join("recent.toml"))
}

/// Read `path`; a missing or unreadable file just means "no history".
///
/// ```ignore
/// let recent = load(&default_path().unwrap());
/// ```
pub fn load(path: &Path) -> Recent {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(path: &Path, recent: &Recent) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = toml::to_string(recent).map_err(io::Error::other)?;
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("sub/recent.toml");
        let recent = Recent {
            origin: "~/Downloads".into(),
            destination: "nas:/srv/\"quoted\"".into(),
            depth: 2,
            lang: Lang::PtBr,
        };
        save(&path, &recent).unwrap();
        assert_eq!(load(&path), recent);
    }

    #[test]
    fn missing_or_corrupt_file_loads_default() {
        let dir = tempdir().unwrap();
        assert_eq!(load(&dir.path().join("none.toml")), Recent::default());
        let bad = dir.path().join("bad.toml");
        std::fs::write(&bad, "not = [valid").unwrap();
        assert_eq!(load(&bad), Recent::default());
    }
}

#[cfg(test)]
mod lang_tests {
    use super::*;

    /// recent.toml files written before the language screen existed must
    /// still load, falling back to English.
    #[test]
    fn file_without_lang_loads_as_english() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recent.toml");
        std::fs::write(
            &path,
            "origin = \"/in\"\ndestination = \"/out\"\ndepth = 1\n",
        )
        .unwrap();
        let recent = load(&path);
        assert_eq!((recent.origin.as_str(), recent.lang), ("/in", Lang::En));
    }
}
