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

use crate::files::file_name;
use crate::location::{Location, Store, resolve_collision, transfer};
use crate::suggest::order_by_recent;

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
    /// [`SortSession::move_to_new`] found the folder already there.
    FolderExists(String),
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
    /// Folders this session created; undo removes them again once empty,
    /// and never touches folders that existed before.
    created_dirs: Vec<PathBuf>,
    index: usize,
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
            created_dirs: Vec::new(),
            index: 0,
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

    /// Counts are derived from the history, so they can never disagree with
    /// [`SortSession::file_statuses`].
    pub fn progress(&self) -> Progress {
        let moved = (self.history.iter())
            .filter(|action| matches!(action, Some(Action::Moved(_))))
            .count();
        let skipped = (self.history.iter())
            .filter(|action| matches!(action, Some(Action::Skipped)))
            .count();
        Progress {
            index: self.index,
            total: self.file_list.len(),
            moved,
            skipped,
        }
    }

    /// Path where the current file currently lives (its moved-to location if it
    /// was moved and we navigated back into it, otherwise its original path).
    pub fn current(&self) -> Option<PathBuf> {
        self.current_source().map(|(_, path)| path)
    }

    /// Store and path of the current file, so a front-end can fetch it for
    /// previewing without holding a lock on the session during a download.
    pub fn current_source(&self) -> Option<(Arc<dyn Store>, PathBuf)> {
        self.source_at(self.index)
    }

    /// Store and path of the next `count` files after the current one, for
    /// background prefetching of remote previews.
    pub fn upcoming(&self, count: usize) -> Vec<(Arc<dyn Store>, PathBuf)> {
        (self.index + 1..self.index + 1 + count)
            .filter_map(|i| self.source_at(i))
            .collect()
    }

    /// Original filename of the current file (for headers/list display).
    pub fn current_original_name(&self) -> Option<String> {
        self.names.get(self.index).cloned()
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

    /// Store and path where file `index` lives now: its moved-to path if it
    /// was moved, otherwise its original path.
    pub fn source_at(&self, index: usize) -> Option<(Arc<dyn Store>, PathBuf)> {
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
    /// Move into a folder that must not exist yet, so a name meant to be new
    /// never merges into an existing folder (including one that differs only
    /// in case on a case-insensitive filesystem, or one deeper than listed).
    pub fn move_to_new(&mut self, subfolder: &str) -> Outcome {
        if self.current_source().is_none() {
            return Outcome::Done;
        }
        if let Err(reason) = check_subfolder(subfolder) {
            return Outcome::MoveError(reason);
        }
        let target_dir = self.destination.root.join(subfolder);
        match self.destination.store.exists(&target_dir) {
            Ok(true) => Outcome::FolderExists(subfolder.to_string()),
            Ok(false) => self.move_to(subfolder),
            Err(e) => Outcome::MoveError(format!("checking folder: {e}")),
        }
    }

    pub fn move_to(&mut self, subfolder: &str) -> Outcome {
        let Some((source_store, source)) = self.current_source() else {
            return Outcome::Done;
        };
        if let Err(reason) = check_subfolder(subfolder) {
            return Outcome::MoveError(reason);
        }
        let dest_store = self.destination.store.clone();
        let target_dir = self.destination.root.join(subfolder);
        if let Err(e) = self.create_target_dir(&target_dir) {
            return Outcome::MoveError(format!("creating directory: {e}"));
        }

        let wanted = target_dir.join(&self.names[self.index]);
        let moved = resolve_collision(dest_store.as_ref(), &wanted).and_then(|dest| {
            transfer(source_store.as_ref(), &source, dest_store.as_ref(), &dest)?;
            Ok(dest)
        });
        match moved {
            Ok(dest_file) => self.record_move(subfolder, dest_file),
            Err(e) => {
                self.prune_created(&target_dir);
                Outcome::MoveError(format!("moving file: {e}"))
            }
        }
    }

    /// Create `target_dir` (and missing parents), remembering which levels
    /// did not exist before so undo can remove exactly those.
    fn create_target_dir(&mut self, target_dir: &Path) -> io::Result<()> {
        if self.is_known_dir(target_dir) {
            // Still created, in case it was removed outside pifbip; it just
            // isn't probed level by level.
            return self.destination.store.create_dir_all(target_dir);
        }
        let missing = self.missing_levels(target_dir)?;
        if let Err(e) = self.destination.store.create_dir_all(target_dir) {
            self.undo_partial_create(&missing);
            return Err(e);
        }
        self.created_dirs.extend(missing);
        Ok(())
    }

    /// A folder already known to exist, so no store round trip is needed
    /// (each `exists` is an ssh call on remote destinations).
    fn is_known_dir(&self, dir: &Path) -> bool {
        let top_level = dir.parent() == Some(self.destination.root.as_path())
            && self.subdirs.iter().any(|d| *d == file_name(dir));
        top_level || self.created_dirs.iter().any(|d| d == dir)
    }

    /// After a failed `create_dir_all`, remove the levels it did manage to
    /// create (deepest first). Any that can't be removed stay recorded so
    /// undo can still prune them.
    fn undo_partial_create(&mut self, missing: &[PathBuf]) {
        let store = &self.destination.store;
        for level in missing {
            if store.exists(level).unwrap_or(false) && store.remove_empty_dir(level).is_err() {
                self.created_dirs.push(level.clone());
            }
        }
    }

    /// `dir` and its parents below the destination root that don't exist yet.
    fn missing_levels(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        let store = &self.destination.store;
        let mut missing = Vec::new();
        let mut level = dir;
        while level != self.destination.root && !store.exists(level)? {
            missing.push(level.to_path_buf());
            let Some(parent) = level.parent() else { break };
            level = parent;
        }
        Ok(missing)
    }

    /// Remove folders this session created, from `dir` upwards, while they
    /// are empty. Stops at the first folder that is kept.
    fn prune_created(&mut self, dir: &Path) {
        let mut level = dir.to_path_buf();
        while let Some(position) = self.created_dirs.iter().position(|d| *d == level) {
            if self.destination.store.remove_empty_dir(&level).is_err() {
                return;
            }
            self.created_dirs.swap_remove(position);
            self.forget_subdir(&level);
            let Some(parent) = level.parent() else { return };
            level = parent.to_path_buf();
        }
    }

    /// Drop a removed top-level folder from the cached listing.
    fn forget_subdir(&mut self, dir: &Path) {
        if dir.parent() != Some(self.destination.root.as_path()) {
            return;
        }
        let name = file_name(dir);
        self.subdirs.retain(|d| *d != name);
        self.recent_dirs.retain(|d| *d != name);
    }

    fn record_move(&mut self, subfolder: &str, dest_file: PathBuf) -> Outcome {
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
        if let Some(Action::Moved(moved_path)) = self.history[self.index].clone() {
            if let Err(e) = self.restore(moved_path, self.index) {
                return Outcome::MoveError(format!("undoing move: {e}"));
            }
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
        if let Some(Action::Moved(moved_path)) = self.history[self.index].clone() {
            if let Err(e) = self.restore(moved_path, self.index) {
                return Outcome::MoveError(format!("undoing move: {e}"));
            }
        }
        self.history[self.index] = None;
        Outcome::Undone
    }

    /// Move file `index` from `moved_path` (destination) back to its origin
    /// path, then remove the folders this session created for it if empty.
    fn restore(&mut self, moved_path: PathBuf, index: usize) -> io::Result<()> {
        transfer(
            self.destination.store.as_ref(),
            &moved_path,
            self.origin.store.as_ref(),
            &self.file_list[index],
        )?;
        if let Some(folder) = moved_path.parent() {
            self.prune_created(folder);
        }
        Ok(())
    }

    /// Rename a destination subfolder. Recent-dir bookkeeping is updated so
    /// suggestions stay consistent.
    pub fn rename_subdir(&mut self, old: &str, new: &str) -> io::Result<()> {
        check_subfolder(old).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        check_folder_name(new).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        if old == new {
            return Ok(());
        }
        let root = &self.destination.root;
        // Over ssh `mv` would move `old` *into* an existing `new`; refuse
        // instead of merging folders by accident. A case-only change is let
        // through: on case-insensitive filesystems `new` "exists" as `old`.
        let case_only = old.to_lowercase() == new.to_lowercase();
        if !case_only && self.destination.store.exists(&root.join(new))? {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("'{new}' already exists in the destination; choose another name"),
            ));
        }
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
        let moved = self
            .history
            .iter_mut()
            .flatten()
            .filter_map(|action| match action {
                Action::Moved(path) => Some(path),
                Action::Skipped => None,
            });
        for path in moved.chain(self.created_dirs.iter_mut()) {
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

/// A rename keeps the folder where it is, so the new name must be a single
/// folder name: a `/` would move it under another folder instead.
fn check_folder_name(name: &str) -> Result<(), String> {
    let mut components = Path::new(name).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(format!(
            "'{name}' is not a folder name; expected a single name without '/', like 'trip-2025'"
        )),
    }
}

#[cfg(test)]
mod tests;
