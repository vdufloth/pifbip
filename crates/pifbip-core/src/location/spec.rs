//! Parsing user input (`~/Downloads`, `nas:/srv/in`, `me@host:photos`) into a
//! [`LocationSpec`].

use std::fmt;
use std::path::PathBuf;

use crate::paths::expand_home;

/// What the user typed, before any connection is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocationSpec {
    Local(PathBuf),
    /// scp-style `host:path`. `host` may be `user@host` or a `~/.ssh/config`
    /// alias; a relative `path` is relative to the remote home.
    Ssh {
        host: String,
        path: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseLocationError {
    Empty,
    NotRemote(String),
    BadHost(String),
}

impl fmt::Display for ParseLocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "location is empty; expected a folder path"),
            Self::NotRemote(input) => write!(
                f,
                "'{input}' is not an SSH location; expected host:/path or user@host:/path"
            ),
            Self::BadHost(host) => write!(
                f,
                "invalid SSH host '{host}'; expected a host name, user@host or ~/.ssh/config alias"
            ),
        }
    }
}

impl std::error::Error for ParseLocationError {}

impl LocationSpec {
    /// Auto-detect: scp-style `host:path` is SSH, anything else is local.
    ///
    /// ```
    /// use pifbip_core::location::LocationSpec;
    /// assert!(matches!(LocationSpec::parse("nas:/srv"), Ok(LocationSpec::Ssh { .. })));
    /// assert!(matches!(LocationSpec::parse("/tmp"), Ok(LocationSpec::Local(_))));
    /// ```
    pub fn parse(input: &str) -> Result<Self, ParseLocationError> {
        let input = non_empty(input)?;
        if split_remote(input).is_some() {
            return Self::parse_ssh(input);
        }
        Ok(Self::parse_local(input))
    }

    /// Force SSH interpretation (the GUI's SSH toggle).
    pub fn parse_ssh(input: &str) -> Result<Self, ParseLocationError> {
        let input = non_empty(input)?;
        let (host, path) =
            split_remote(input).ok_or_else(|| ParseLocationError::NotRemote(input.to_string()))?;
        validate_host(host)?;
        Ok(Self::Ssh {
            host: host.to_string(),
            path: remote_path(path),
        })
    }

    /// Force local interpretation, expanding a leading `~`.
    pub fn parse_local(input: &str) -> Self {
        Self::Local(expand_home(input.trim()))
    }
}

fn non_empty(input: &str) -> Result<&str, ParseLocationError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ParseLocationError::Empty);
    }
    Ok(trimmed)
}

/// `host:path` when a colon appears before any slash (so `./a:b` stays local).
/// On Windows `C:\Users` is a drive, not a host named `C`.
fn split_remote(input: &str) -> Option<(&str, &str)> {
    let (host, path) = input.split_once(':')?;
    if host.is_empty() || host.contains('/') || host.contains('\\') {
        return None;
    }
    if cfg!(windows) && is_drive_letter(host) {
        return None;
    }
    Some((host, path))
}

/// A single ASCII letter, as in the `C` of `C:\Users`.
fn is_drive_letter(host: &str) -> bool {
    host.len() == 1 && host.chars().all(|c| c.is_ascii_alphabetic())
}

/// Reject hosts ssh would parse as options (`-oProxyCommand=…`) or that
/// contain whitespace.
fn validate_host(host: &str) -> Result<(), ParseLocationError> {
    if host.starts_with('-') || host.chars().any(char::is_whitespace) {
        return Err(ParseLocationError::BadHost(host.to_string()));
    }
    Ok(())
}

/// Remote paths are single-quoted in commands, so `~` would not expand there;
/// rewrite it as a path relative to the remote home (the ssh working dir).
fn remote_path(path: &str) -> PathBuf {
    match path {
        "" | "~" => PathBuf::from("."),
        _ => PathBuf::from(path.strip_prefix("~/").unwrap_or(path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ssh(host: &str, path: &str) -> LocationSpec {
        LocationSpec::Ssh {
            host: host.into(),
            path: path.into(),
        }
    }

    #[test]
    fn parse_detects_scp_style() {
        assert_eq!(
            LocationSpec::parse("nas:/srv/in"),
            Ok(ssh("nas", "/srv/in"))
        );
        assert_eq!(
            LocationSpec::parse("me@h:photos"),
            Ok(ssh("me@h", "photos"))
        );
    }

    #[test]
    fn parse_keeps_paths_with_colon_after_slash_local() {
        assert_eq!(
            LocationSpec::parse("./a:b"),
            Ok(LocationSpec::Local("./a:b".into()))
        );
    }

    #[test]
    fn remote_tilde_becomes_relative_to_home() {
        assert_eq!(LocationSpec::parse_ssh("h:~/x"), Ok(ssh("h", "x")));
        assert_eq!(LocationSpec::parse_ssh("h:"), Ok(ssh("h", ".")));
    }

    #[test]
    fn parse_ssh_rejects_local_input() {
        assert_eq!(
            LocationSpec::parse_ssh("/tmp"),
            Err(ParseLocationError::NotRemote("/tmp".into()))
        );
    }

    #[test]
    fn option_like_host_is_rejected() {
        assert_eq!(
            LocationSpec::parse("-oProxyCommand=x:/"),
            Err(ParseLocationError::BadHost("-oProxyCommand=x".into()))
        );
    }

    #[test]
    fn single_letters_are_drive_letters() {
        assert!(is_drive_letter("C"));
        assert!(!is_drive_letter("nas"));
        assert!(!is_drive_letter("1"));
    }

    #[test]
    fn empty_input_is_an_error() {
        assert_eq!(LocationSpec::parse("  "), Err(ParseLocationError::Empty));
    }

    #[test]
    fn local_tilde_expands_to_home() {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        assert_eq!(
            LocationSpec::parse_local("~/d"),
            LocationSpec::Local(home.join("d"))
        );
    }
}
