//! Where files live: the local filesystem or a remote host over SSH.
//!
//! A [`Store`] performs file operations on absolute paths inside one
//! filesystem (local disk, or one SSH host). A [`Location`] is a store plus
//! the root folder the user picked. [`transfer`] moves a file between any two
//! stores, falling back to copy-verify-delete when they differ.

mod local;
pub mod shell;
mod spec;
mod ssh;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use local::LocalStore;
pub use spec::{LocationSpec, ParseLocationError};
pub use ssh::{SshOptions, SshStore};

/// File operations on one filesystem. Paths are absolute within that store.
///
/// Implementations are blocking; front-ends run them off the UI thread.
pub trait Store: Send + Sync {
    /// Identity of the underlying filesystem: equal ids mean a plain rename
    /// moves files between them (e.g. `"local"`, `"ssh:nas"`).
    fn store_id(&self) -> String;
    /// Human-readable form of `path`, e.g. `~/Downloads` or `nas:/srv/in`.
    fn display(&self, path: &Path) -> String;
    /// Files under `root`, up to `depth` subfolder levels, hidden skipped, sorted.
    fn list_files(&self, root: &Path, depth: u16) -> io::Result<Vec<PathBuf>>;
    /// Names of non-hidden immediate subfolders of `dir`, unsorted.
    fn list_subdirs(&self, dir: &Path) -> io::Result<Vec<String>>;
    fn exists(&self, path: &Path) -> io::Result<bool>;
    fn is_dir(&self, path: &Path) -> io::Result<bool>;
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
    /// Move within this store.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    /// Remove `path` only if it is an empty folder; fails otherwise.
    fn remove_empty_dir(&self, path: &Path) -> io::Result<()>;
    fn file_size(&self, path: &Path) -> io::Result<u64>;
    /// A local path holding the file's bytes: the path itself for local
    /// stores, a cached download for remote ones.
    fn fetch_local(&self, path: &Path) -> io::Result<PathBuf>;
    /// Copy the local file `local` to `dest` in this store.
    fn upload(&self, local: &Path, dest: &Path) -> io::Result<()>;
}

/// A store plus the root folder the user chose in it.
#[derive(Clone)]
pub struct Location {
    pub store: Arc<dyn Store>,
    pub root: PathBuf,
}

impl Location {
    /// A local folder (no existence check; see [`Location::open`]).
    ///
    /// ```
    /// let here = pifbip_core::location::Location::local(".".into());
    /// assert_eq!(here.store.store_id(), "local");
    /// ```
    pub fn local(root: PathBuf) -> Self {
        Self {
            store: Arc::new(LocalStore),
            root,
        }
    }

    /// Resolve `spec` into a ready location, connecting over SSH if needed,
    /// and check that the root is an existing folder.
    pub fn open(spec: &LocationSpec, ssh_options: &SshOptions) -> io::Result<Self> {
        let location = match spec {
            LocationSpec::Local(path) => Self::local(
                path.canonicalize()
                    .map_err(|e| io::Error::new(e.kind(), format!("'{}': {e}", path.display())))?,
            ),
            LocationSpec::Ssh { host, path } => Self {
                store: Arc::new(SshStore::connect(host, ssh_options.clone())?),
                root: path.clone(),
            },
        };
        location.ensure_dir()?;
        Ok(location)
    }

    /// Open origin and destination together: in parallel, and over one shared
    /// connection when both are on the same SSH host, so moves between them
    /// are remote renames rather than downloads and uploads. Errors name the
    /// side that failed.
    pub fn open_pair(
        origin: &LocationSpec,
        destination: &LocationSpec,
        ssh_options: &SshOptions,
    ) -> io::Result<(Self, Self)> {
        if let Some(store) = shared_host_store(origin, destination, ssh_options)? {
            let origin = Self::on_store(store.clone(), origin).map_err(labelled("origin"))?;
            let destination =
                Self::on_store(store, destination).map_err(labelled("destination"))?;
            return Ok((origin, destination));
        }
        std::thread::scope(|scope| {
            let origin = scope.spawn(|| Self::open(origin, ssh_options));
            let destination = Self::open(destination, ssh_options).map_err(labelled("destination"));
            let origin = origin
                .join()
                .unwrap_or_else(|_| Err(io::Error::other("connection thread crashed")))
                .map_err(labelled("origin"));
            Ok((origin?, destination?))
        })
    }

    /// A location on an already-connected `store`, checked to be a folder.
    fn on_store(store: Arc<dyn Store>, spec: &LocationSpec) -> io::Result<Self> {
        let root = match spec {
            LocationSpec::Local(path) | LocationSpec::Ssh { path, .. } => path.clone(),
        };
        let location = Self { store, root };
        location.ensure_dir()?;
        Ok(location)
    }

    /// Display label for headers, e.g. `nas:/srv/photos`.
    pub fn label(&self) -> String {
        self.store.display(&self.root)
    }

    fn ensure_dir(&self) -> io::Result<()> {
        if self.store.is_dir(&self.root)? {
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            format!("'{}' is not an existing folder", self.label()),
        ))
    }
}

/// One connection for both specs when they name the same SSH host.
fn shared_host_store(
    origin: &LocationSpec,
    destination: &LocationSpec,
    ssh_options: &SshOptions,
) -> io::Result<Option<Arc<dyn Store>>> {
    let (LocationSpec::Ssh { host, .. }, LocationSpec::Ssh { host: other, .. }) =
        (origin, destination)
    else {
        return Ok(None);
    };
    if host != other {
        return Ok(None);
    }
    let store = SshStore::connect(host, ssh_options.clone()).map_err(labelled("origin"))?;
    Ok(Some(Arc::new(store)))
}

/// Prefix an error with the side it came from, e.g. `origin: …`.
fn labelled(side: &'static str) -> impl Fn(io::Error) -> io::Error {
    move |e| io::Error::new(e.kind(), format!("{side}: {e}"))
}

/// Move `from` (in `source`) to `to` (in `target`).
///
/// Same store: a rename. Different stores: fetch locally, upload, verify the
/// size, and only then delete the original, so a failed or partial copy never
/// loses the file.
pub fn transfer(source: &dyn Store, from: &Path, target: &dyn Store, to: &Path) -> io::Result<()> {
    if source.store_id() == target.store_id() {
        return target.rename(from, to);
    }
    let local_copy = source.fetch_local(from)?;
    target.upload(&local_copy, to)?;
    // The local copy's size stands in for the source's: no extra round trip.
    let expected = std::fs::metadata(&local_copy)?.len();
    verify_size(expected, source, from, target, to)?;
    source.remove_file(from).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!(
                "copied to '{}' but could not remove the original '{}': {e}",
                target.display(to),
                source.display(from)
            ),
        )
    })
}

fn verify_size(
    expected: u64,
    source: &dyn Store,
    from: &Path,
    target: &dyn Store,
    to: &Path,
) -> io::Result<()> {
    let actual = target.file_size(to)?;
    if expected == actual {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "copy of '{}' to '{}' is {actual} bytes, expected {expected}; original kept",
        source.display(from),
        target.display(to)
    )))
}

/// First free name for `wanted` in `store`: `a.txt`, then `a_1.txt`, `a_2.txt`, …
pub fn resolve_collision(store: &dyn Store, wanted: &Path) -> io::Result<PathBuf> {
    if !store.exists(wanted)? {
        return Ok(wanted.to_path_buf());
    }
    let stem = wanted.file_stem().unwrap_or_default().to_string_lossy();
    let ext = wanted
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let parent = wanted.parent().unwrap_or(Path::new("."));
    for counter in 1u32.. {
        let candidate = parent.join(format!("{stem}_{counter}{ext}"));
        if !store.exists(&candidate)? {
            return Ok(candidate);
        }
    }
    unreachable!(
        "u32 counter space exhausted resolving '{}'",
        wanted.display()
    )
}

#[cfg(test)]
mod tests;
