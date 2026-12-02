//! [`SortSession`] — the UI-agnostic file-sorting state machine.
//!
//! Lifted out of the original CLI `main.rs` loop so both front-ends drive the
//! identical engine: preview the current file, choose a destination subfolder
//! (move), skip it, or step back and undo. Origin and destination are
//! [`Location`]s, so either side may be local or remote (SSH). It performs
//! file moves but no terminal/UI I/O; results are reported via [`Outcome`].

use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use crate::location::{Location, Store, resolve_collision, transfer};
use crate::suggest::{order_by_recent, rank_subdirs};

/// What happened to a file, tracked per index so navigation can undo it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    /// Moved to this path inside the destination store.
    Moved(PathBuf),
    Skipped,
}

/// Per-file state for list views.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileStatus {
    Pending,
    Moved,
    Skipped,
}

/// Snapshot of progress for headers/status lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub index: usize,
    pub total: usize,
    pub moved: usize,
    pub skipped: usize,
}

/// Result of a mutating call, for the front-end to report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Moved {
        subfolder: String,
        dest_name: String,
    },
    Skipped,
    Undone,
    MoveError(String),
    AtStart,
    Done,
}

pub struct SortSession {
    origin: Location,
    destination: Location,
    file_list: Vec<PathBuf>,
    /// Display names of `file_list`, built once and shared with front-ends.
    names: Arc<[String]>,
    history: Vec<Option<Action>>,
    recent_dirs: Vec<String>,
    /// Destination subfolders, cached so suggestions never hit the network.
    subdirs: Vec<String>,
    index: usize,
    moved: usize,
    skipped: usize,
}

impl SortSession {
    /// Scan `origin` up to `depth` for files and read the destination's
    /// subfolders.
    ///
    /// ```no_run
    /// use pifbip_core::{SortSession, location::Location};
    /// let session = SortSession::open(
    ///     Location::local("/tmp/in".into()),
    ///     Location::local("/tmp/out".into()),
    ///     0,
    /// )?;
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn open(origin: Location, destination: Location, depth: u16) -> io::Result<Self> {
        let file_list = origin.store.list_files(&origin.root, depth)?;
        Self::from_file_list(file_list, origin, destination)
    }

    /// Build a session from a pre-computed file list (paths in `origin`'s store).
    pub fn from_file_list(
        file_list: Vec<PathBuf>,
        origin: Location,
        destination: Location,
    ) -> io::Result<Self> {
        let history = file_list.iter().map(|_| None).collect();
        let names = file_list.iter().map(|p| file_name(p)).collect();
        let mut session = Self {
            origin,
            destination,
            file_list,
            names,
            history,
            recent_dirs: Vec::new(),
            subdirs: Vec::new(),
            index: 0,
            moved: 0,
            skipped: 0,
        };
        session.refresh_subdirs()?;
        Ok(session)
    }

    // --- queries -----------------------------------------------------------

    pub fn is_done(&self) -> bool {
        self.index >= self.file_list.len()
    }

    pub fn total(&self) -> usize {
        self.file_list.len()
    }

    pub fn origin(&self) -> &Location {
        &self.origin
    }

    pub fn destination(&self) -> &Location {
        &self.destination
    }

    pub fn progress(&self) -> Progress {
        Progress {
            index: self.index,
            total: self.file_list.len(),
            moved: self.moved,
            skipped: self.skipped,
        }
    }

    /// Path where the current file currently lives (its moved-to location if it
    /// was moved and we navigated back into it, otherwise its original path).
    pub fn current(&self) -> Option<PathBuf> {
        self.file_at(self.index).map(|(_, path)| path)
    }

    /// Store and path of the current file, so a front-end can fetch it for
    /// previewing without holding a lock on the session during a download.
    pub fn current_source(&self) -> Option<(Arc<dyn Store>, PathBuf)> {
        self.file_at(self.index)
    }

    /// Store and path of the next `count` files after the current one, for
    /// background prefetching of remote previews.
    pub fn upcoming(&self, count: usize) -> Vec<(Arc<dyn Store>, PathBuf)> {
        (self.index + 1..self.index + 1 + count)
            .filter_map(|i| self.file_at(i))
            .collect()
    }

    /// Original filename of the current file (for headers/list display).
    pub fn current_original_name(&self) -> Option<String> {
        self.file_list.get(self.index).map(|p| file_name(p))
    }

    /// Index of the file currently being decided.
    pub fn index(&self) -> usize {
        self.index
    }

    /// Original file names in listing order (for a GUI file list). Shared,
    /// so taking it after every operation costs no copies.
    pub fn file_names(&self) -> Arc<[String]> {
        self.names.clone()
    }

    /// Status of every file, aligned with [`SortSession::file_names`].
    pub fn file_statuses(&self) -> Vec<FileStatus> {
        self.history
            .iter()
            .map(|action| match action {
                None => FileStatus::Pending,
                Some(Action::Moved(_)) => FileStatus::Moved,
                Some(Action::Skipped) => FileStatus::Skipped,
            })
            .collect()
    }

    /// Destination subfolders: most recently used first, then alphabetical.
    pub fn subdir_listing(&self) -> Vec<String> {
        order_by_recent(&self.subdirs, &self.recent_dirs)
    }

    /// Fuzzy-ranked subfolder suggestions for `input` (best first). An empty
    /// input returns the full listing in listing order.
    pub fn subdir_suggestions(&self, input: &str) -> Vec<String> {
        rank_subdirs(self.subdir_listing(), input)
    }

    fn file_at(&self, index: usize) -> Option<(Arc<dyn Store>, PathBuf)> {
        let original = self.file_list.get(index)?;
        match &self.history[index] {
            Some(Action::Moved(moved_to)) => {
                Some((self.destination.store.clone(), moved_to.clone()))
            }
            _ => Some((self.origin.store.clone(), original.clone())),
        }
    }

    // --- mutations ---------------------------------------------------------

    /// Re-read the destination's subfolders (after outside changes).
    pub fn refresh_subdirs(&mut self) -> io::Result<()> {
        let dest = &self.destination;
        self.subdirs = dest.store.list_subdirs(&dest.root)?;
        Ok(())
    }

    /// Advance past a file that no longer exists, without recording history or
    /// adjusting counts (mirrors the original `!exists -> i += 1; continue`).
    pub fn skip_missing(&mut self) {
        self.index += 1;
    }

    /// Move the current file into `subfolder` under the destination, then
    /// advance. On any error the session stays on the same file, so a network
    /// hiccup never silently passes over it.
    pub fn move_to(&mut self, subfolder: &str) -> Outcome {
        let Some((source_store, source)) = self.file_at(self.index) else {
            return Outcome::Done;
        };
        if let Err(reason) = check_subfolder(subfolder) {
            return Outcome::MoveError(reason);
        }
        let dest_store = self.destination.store.clone();
        let target_dir = self.destination.root.join(subfolder);
        if let Err(e) = dest_store.create_dir_all(&target_dir) {
            return Outcome::MoveError(format!("creating directory: {e}"));
        }

        let original_name = file_name(&self.file_list[self.index]);
        let moved = resolve_collision(dest_store.as_ref(), &target_dir.join(&original_name))
            .and_then(|dest| {
                transfer(source_store.as_ref(), &source, dest_store.as_ref(), &dest)?;
                Ok(dest)
            });
        match moved {
            Ok(dest_file) => self.record_move(subfolder, dest_file),
            Err(e) => Outcome::MoveError(format!("moving file: {e}")),
        }
    }

    fn record_move(&mut self, subfolder: &str, dest_file: PathBuf) -> Outcome {
        match &self.history[self.index] {
            Some(Action::Moved(_)) => {} // re-doing, already counted
            Some(Action::Skipped) => {
                self.skipped -= 1;
                self.moved += 1;
            }
            None => self.moved += 1,
        }
        let dest_name = file_name(&dest_file);
        self.history[self.index] = Some(Action::Moved(dest_file));
        self.remember_subdir(subfolder);
        self.index += 1;
        Outcome::Moved {
            subfolder: subfolder.to_string(),
            dest_name,
        }
    }

    fn remember_subdir(&mut self, subfolder: &str) {
        self.recent_dirs.retain(|d| d != subfolder);
        self.recent_dirs.insert(0, subfolder.to_string());
        let top_level = subfolder.split('/').next().unwrap_or(subfolder);
        if !self.subdirs.iter().any(|d| d == top_level) {
            self.subdirs.push(top_level.to_string());
        }
    }

    /// Skip the current file (undoing any prior move), then advance.
    pub fn skip(&mut self) -> Outcome {
        if self.is_done() {
            return Outcome::Done;
        }
        // A previously moved file goes back to its origin first; if that
        // fails, nothing changes so the move can still be undone later.
        if let Some(Action::Moved(moved_path)) = &self.history[self.index] {
            if let Err(e) = self.restore(moved_path.clone(), self.index) {
                return Outcome::MoveError(format!("undoing move: {e}"));
            }
            self.moved -= 1;
        }

        if !matches!(self.history[self.index], Some(Action::Skipped)) {
            self.skipped += 1;
        }
        self.history[self.index] = Some(Action::Skipped);
        self.index += 1;
        Outcome::Skipped
    }

    /// Step back to the previous file and undo whatever happened to it.
    pub fn go_back(&mut self) -> Outcome {
        if self.index == 0 {
            return Outcome::AtStart;
        }
        self.index -= 1;
        match &self.history[self.index] {
            Some(Action::Moved(moved_path)) => {
                if let Err(e) = self.restore(moved_path.clone(), self.index) {
                    return Outcome::MoveError(format!("undoing move: {e}"));
                }
                self.moved -= 1;
            }
            Some(Action::Skipped) => self.skipped -= 1,
            None => {}
        }
        self.history[self.index] = None;
        Outcome::Undone
    }

    /// Move file `index` from `moved_path` (destination) back to its origin path.
    fn restore(&self, moved_path: PathBuf, index: usize) -> io::Result<()> {
        transfer(
            self.destination.store.as_ref(),
            &moved_path,
            self.origin.store.as_ref(),
            &self.file_list[index],
        )
    }

    /// Rename a destination subfolder. Recent-dir bookkeeping is updated so
    /// suggestions stay consistent.
    pub fn rename_subdir(&mut self, old: &str, new: &str) -> io::Result<()> {
        for name in [old, new] {
            check_subfolder(name).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        }
        let root = &self.destination.root;
        self.destination
            .store
            .rename(&root.join(old), &root.join(new))?;
        for name in self.recent_dirs.iter_mut().chain(self.subdirs.iter_mut()) {
            if name == old {
                *name = new.to_string();
            }
        }
        self.repoint_history(&root.join(old), &root.join(new));
        Ok(())
    }

    /// Files moved into a renamed folder now live under its new name; without
    /// this, undoing them would look for the old path and fail.
    fn repoint_history(&mut self, old_dir: &Path, new_dir: &Path) {
        for action in self.history.iter_mut().flatten() {
            let Action::Moved(path) = action else {
                continue;
            };
            if let Ok(rest) = path.strip_prefix(old_dir) {
                *path = new_dir.join(rest);
            }
        }
    }
}

/// Accept only relative folder names inside the destination: `Path::join`
/// with an absolute path replaces the root, and `..` climbs out of it, so a
/// typo like `/photos` would otherwise move files outside the destination.
///
/// ```ignore
/// assert!(check_subfolder("photos/2026").is_ok());
/// assert!(check_subfolder("../x").is_err());
/// ```
fn check_subfolder(subfolder: &str) -> Result<(), String> {
    let path = Path::new(subfolder);
    let mut components = path.components();
    let only_inside = components
        .clone()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    let names_a_folder = components.any(|c| matches!(c, Component::Normal(_)));
    if only_inside && names_a_folder {
        return Ok(());
    }
    Err(format!(
        "'{subfolder}' is not a folder inside the destination; expected a relative name like 'photos/2026'"
    ))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}

#[cfg(test)]
mod tests;
