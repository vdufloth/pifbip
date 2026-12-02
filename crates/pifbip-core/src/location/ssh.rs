//! [`Store`] on a remote host, driven through the system `ssh` binary.
//!
//! One ControlMaster connection is opened per store and every operation is a
//! short command multiplexed over it, so `~/.ssh/config` aliases, ssh-agent,
//! known_hosts and ProxyJump all behave exactly as in a terminal. `BatchMode`
//! is forced: a GUI cannot answer password prompts, so key/agent auth is
//! required.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Condvar, Mutex, MutexGuard, Once, PoisonError};

use super::Store;
use super::shell;
use crate::files::unique_id;
use crate::paths::cache_dir;

const DEFAULT_CONNECT_TIMEOUT_SECS: u32 = 10;

/// Extra knobs for the `ssh` invocations, injected so tests can isolate
/// `known_hosts` without touching the user's `~/.ssh`.
#[derive(Clone, Debug)]
pub struct SshOptions {
    /// Passed to every `ssh` call before the host, e.g. `["-o", "Port=2222"]`.
    pub extra_args: Vec<String>,
    pub connect_timeout_secs: u32,
}

impl Default for SshOptions {
    fn default() -> Self {
        Self {
            extra_args: Vec::new(),
            connect_timeout_secs: DEFAULT_CONNECT_TIMEOUT_SECS,
        }
    }
}

pub struct SshStore {
    host: String,
    control_path: PathBuf,
    options: SshOptions,
    /// Downloads for previews and cross-store moves; removed on drop.
    cache_dir: PathBuf,
    /// Cache files being downloaded right now. Previews and prefetches often
    /// ask for the same file at once; later callers wait for the first
    /// download instead of fetching (and overwriting) it again.
    downloads: Mutex<HashSet<PathBuf>>,
    download_finished: Condvar,
}

/// Exclusive right to download one cache file; released (waking waiters)
/// when dropped.
struct DownloadTurn<'a> {
    store: &'a SshStore,
    cached: PathBuf,
}

impl Drop for DownloadTurn<'_> {
    fn drop(&mut self) {
        self.store.in_flight().remove(&self.cached);
        self.store.download_finished.notify_all();
    }
}

impl SshStore {
    /// Open a ControlMaster connection to `host` (anything `ssh` accepts:
    /// alias, `user@host`). Fails with ssh's own message on auth errors.
    pub fn connect(host: &str, options: SshOptions) -> io::Result<Self> {
        // Windows' OpenSSH has no ControlMaster, which every operation here
        // multiplexes over; say so instead of failing with a cryptic error.
        if cfg!(windows) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("ssh {host}: SSH locations are not supported on Windows yet"),
            ));
        }
        static SWEEP: Once = Once::new();
        SWEEP.call_once(|| sweep_stale(&runtime_dir(), &cache_root(), &process_alive));
        let id = unique_id();
        let cache_dir = cache_root().join(format!("{CACHE_PREFIX}{id}"));
        fs::create_dir_all(&cache_dir)?;
        let store = Self {
            host: host.to_string(),
            control_path: runtime_dir().join(format!("{SOCKET_PREFIX}{id}{SOCKET_SUFFIX}")),
            options,
            cache_dir,
            downloads: Mutex::new(HashSet::new()),
            download_finished: Condvar::new(),
        };
        store.start_master()?;
        Ok(store)
    }

    fn start_master(&self) -> io::Result<()> {
        // `-f` backgrounds only after auth succeeds, so the exit status tells
        // us whether we are connected. Its stderr goes to a file because the
        // forked master would otherwise hold a pipe open forever.
        let log_path = self.cache_dir.join("connect.log");
        let status = self
            .base_command()
            .args([
                "-f",
                "-N",
                "-o",
                "ControlMaster=yes",
                "-o",
                "ControlPersist=no",
            ])
            .arg("-o")
            .arg(format!(
                "ConnectTimeout={}",
                self.options.connect_timeout_secs
            ))
            .arg(&self.host)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(File::create(&log_path)?)
            .status()?;
        if status.success() {
            return Ok(());
        }
        let reason = fs::read_to_string(&log_path).unwrap_or_default();
        Err(io::Error::new(
            io::ErrorKind::ConnectionRefused,
            format!(
                "ssh {}: cannot connect ({status}): {}",
                self.host,
                reason.trim()
            ),
        ))
    }

    fn base_command(&self) -> Command {
        let mut command = Command::new("ssh");
        command
            .args(["-o", "BatchMode=yes", "-o", "ServerAliveInterval=15"])
            .arg("-o")
            .arg(control_path_option(&self.control_path))
            .args(&self.options.extra_args);
        command
    }

    /// `script` on the host, with stdin closed unless the caller replaces it.
    fn remote(&self, script: &str) -> Command {
        let mut command = self.base_command();
        command.arg(&self.host).arg(script).stdin(Stdio::null());
        command
    }

    /// Run `script`, returning stdout; any non-zero exit is an error.
    fn run(&self, script: &str) -> io::Result<Vec<u8>> {
        let output = self.remote(script).output()?;
        self.check(script, &output)?;
        Ok(output.stdout)
    }

    /// Run a `test` probe: exit 0 → true, 1 → false, anything else → error.
    fn probe(&self, script: &str) -> io::Result<bool> {
        let output = self.remote(script).output()?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(self.command_error(script, &output)),
        }
    }

    fn check(&self, script: &str, output: &Output) -> io::Result<()> {
        if output.status.success() {
            return Ok(());
        }
        Err(self.command_error(script, output))
    }

    fn command_error(&self, script: &str, output: &Output) -> io::Error {
        io::Error::other(format!(
            "ssh {}: `{script}` failed ({}): {}",
            self.host,
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }

    fn cache_path(&self, remote: &Path) -> PathBuf {
        let relative = remote.strip_prefix("/").unwrap_or(remote);
        self.cache_dir.join("files").join(relative)
    }

    /// Forget the cached download of `remote` once its content may change.
    /// Without this, a later file arriving at the same path (e.g. after an
    /// undo) would be served from the stale cache and moved with the wrong
    /// bytes.
    fn in_flight(&self) -> MutexGuard<'_, HashSet<PathBuf>> {
        self.downloads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Wait until nobody else is downloading `cached`, then claim it.
    fn download_turn(&self, cached: &Path) -> DownloadTurn<'_> {
        let mut in_flight = self.in_flight();
        while in_flight.contains(cached) {
            in_flight = self
                .download_finished
                .wait(in_flight)
                .unwrap_or_else(PoisonError::into_inner);
        }
        in_flight.insert(cached.to_path_buf());
        DownloadTurn {
            store: self,
            cached: cached.to_path_buf(),
        }
    }

    /// Download `remote` into `cached` through a `.part` file, so readers
    /// never see a half-written file.
    fn download(&self, remote: &Path, cached: &Path) -> io::Result<()> {
        if let Some(parent) = cached.parent() {
            fs::create_dir_all(parent)?;
        }
        let part = shell::part_path(cached);
        let script = shell::read_cmd(remote);
        let output = self.remote(&script).stdout(File::create(&part)?).output()?;
        self.check(&script, &output)?;
        fs::rename(&part, cached)
    }

    /// Drop the cached copy of `remote`. A renamed folder takes its cached
    /// children with it, or they would be served for different files that
    /// later take the old path.
    fn forget_cached(&self, remote: &Path) {
        let cached = self.cache_path(remote);
        if cached.is_dir() {
            let _ = fs::remove_dir_all(cached);
        } else {
            let _ = fs::remove_file(cached);
        }
    }
}

impl Store for SshStore {
    fn store_id(&self) -> String {
        format!("ssh:{}", self.host)
    }

    fn display(&self, path: &Path) -> String {
        format!("{}:{}", self.host, path.display())
    }

    fn list_files(&self, root: &Path, depth: u16) -> io::Result<Vec<PathBuf>> {
        let stdout = self.run(&shell::list_files_cmd(root, depth))?;
        Ok(shell::parse_find_output(&stdout, root))
    }

    fn list_subdirs(&self, dir: &Path) -> io::Result<Vec<String>> {
        let stdout = self.run(&shell::list_subdirs_cmd(dir))?;
        let names = shell::parse_find_output(&stdout, Path::new(""))
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        Ok(names)
    }

    fn exists(&self, path: &Path) -> io::Result<bool> {
        self.probe(&shell::test_cmd('e', path))
    }

    fn is_dir(&self, path: &Path) -> io::Result<bool> {
        self.probe(&shell::test_cmd('d', path))
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.run(&shell::mkdir_cmd(path)).map(|_| ())
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.forget_cached(from);
        self.forget_cached(to);
        self.run(&shell::rename_cmd(from, to)).map(|_| ())
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.forget_cached(path);
        self.run(&shell::remove_cmd(path)).map(|_| ())
    }

    fn remove_empty_dir(&self, path: &Path) -> io::Result<()> {
        self.run(&shell::rmdir_cmd(path)).map(|_| ())
    }

    fn file_size(&self, path: &Path) -> io::Result<u64> {
        let stdout = self.run(&shell::size_cmd(path))?;
        let text = String::from_utf8_lossy(&stdout);
        text.trim().parse().map_err(|e| {
            io::Error::other(format!(
                "ssh {}: size of '{}' was '{}', expected an integer: {e}",
                self.host,
                path.display(),
                text.trim()
            ))
        })
    }

    fn fetch_local(&self, path: &Path) -> io::Result<PathBuf> {
        let cached = self.cache_path(path);
        let _turn = self.download_turn(&cached);
        if !cached.exists() {
            self.download(path, &cached)?;
        }
        Ok(cached)
    }

    fn upload(&self, local: &Path, dest: &Path) -> io::Result<()> {
        self.forget_cached(dest);
        let script = shell::write_cmd(dest);
        let output = self.remote(&script).stdin(File::open(local)?).output()?;
        self.check(&script, &output)
    }
}

impl Drop for SshStore {
    fn drop(&mut self) {
        stop_master(&self.control_path);
        let _ = fs::remove_dir_all(&self.cache_dir);
    }
}

/// Ask the master behind `control_path` to exit. The host argument is a
/// placeholder: `-O` talks to the local socket only.
fn stop_master(control_path: &Path) {
    let _ = Command::new("ssh")
        .arg("-o")
        .arg(control_path_option(control_path))
        .args(["-O", "exit", "pifbip-master"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// `ControlPath=…` with `%` escaped, since ssh expands `%` tokens there.
fn control_path_option(control_path: &Path) -> String {
    let raw = control_path.to_string_lossy().replace('%', "%%");
    format!("ControlPath={raw}")
}

const SOCKET_PREFIX: &str = "pifbip-";
const SOCKET_SUFFIX: &str = ".sock";
const CACHE_PREFIX: &str = "ssh-";

/// Clean up after earlier runs that crashed or were killed before `Drop`
/// ran: stop their orphaned ssh masters and delete their caches. Entries are
/// named `<prefix><pid>-<n>`, so only those of dead processes are touched.
fn sweep_stale(runtime: &Path, cache: &Path, is_alive: &dyn Fn(u32) -> bool) {
    for socket in stale_entries(runtime, SOCKET_PREFIX, SOCKET_SUFFIX, is_alive) {
        stop_master(&socket);
        let _ = fs::remove_file(&socket);
    }
    for dir in stale_entries(cache, CACHE_PREFIX, "", is_alive) {
        let _ = fs::remove_dir_all(&dir);
    }
}

fn stale_entries(
    dir: &Path,
    prefix: &str,
    suffix: &str,
    is_alive: &dyn Fn(u32) -> bool,
) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            owner_pid(&name.to_string_lossy(), prefix, suffix).is_some_and(|pid| !is_alive(pid))
        })
        .map(|entry| entry.path())
        .collect()
}

/// The pid in `<prefix><pid>-<n><suffix>`, e.g. `pifbip-4242-0.sock` → 4242.
///
/// ```ignore
/// assert_eq!(owner_pid("pifbip-4242-0.sock", "pifbip-", ".sock"), Some(4242));
/// ```
fn owner_pid(name: &str, prefix: &str, suffix: &str) -> Option<u32> {
    let core = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
    let (pid, counter) = core.split_once('-')?;
    counter.parse::<u32>().ok()?;
    pid.parse().ok()
}

/// Whether process `pid` still runs. Only Linux can tell cheaply (`/proc`);
/// elsewhere every owner counts as alive, so nothing is ever swept by mistake.
fn process_alive(pid: u32) -> bool {
    if cfg!(target_os = "linux") {
        return Path::new("/proc").join(pid.to_string()).exists();
    }
    true
}

/// Unix socket paths are limited to ~104 bytes, so prefer the short
/// `$XDG_RUNTIME_DIR` over a deep cache path.
fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

fn cache_root() -> PathBuf {
    cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("pifbip")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_pid_reads_only_pifbip_names() {
        assert_eq!(
            owner_pid("pifbip-4242-0.sock", SOCKET_PREFIX, SOCKET_SUFFIX),
            Some(4242)
        );
        assert_eq!(owner_pid("ssh-7-3", CACHE_PREFIX, ""), Some(7));
        assert_eq!(
            owner_pid("pifbip-x-0.sock", SOCKET_PREFIX, SOCKET_SUFFIX),
            None
        );
        assert_eq!(
            owner_pid("pifbip-4242.sock", SOCKET_PREFIX, SOCKET_SUFFIX),
            None
        );
        assert_eq!(
            owner_pid("other-1-0.sock", SOCKET_PREFIX, SOCKET_SUFFIX),
            None
        );
    }

    #[test]
    fn sweep_removes_only_entries_of_dead_processes() {
        let runtime = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        for name in ["pifbip-1-0.sock", "pifbip-2-0.sock", "unrelated.sock"] {
            fs::write(runtime.path().join(name), b"").unwrap();
        }
        for name in ["ssh-1-0", "ssh-2-0"] {
            fs::create_dir(cache.path().join(name)).unwrap();
        }

        sweep_stale(runtime.path(), cache.path(), &|pid| pid == 2);

        assert!(!runtime.path().join("pifbip-1-0.sock").exists());
        assert!(runtime.path().join("pifbip-2-0.sock").exists());
        assert!(runtime.path().join("unrelated.sock").exists());
        assert!(!cache.path().join("ssh-1-0").exists());
        assert!(cache.path().join("ssh-2-0").exists());
    }

    #[test]
    fn control_path_escapes_percent() {
        assert_eq!(
            control_path_option(Path::new("/run/a%b.sock")),
            "ControlPath=/run/a%%b.sock"
        );
    }
}
