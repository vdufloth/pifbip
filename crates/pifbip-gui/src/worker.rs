//! Background work. Every session operation may touch the network (SSH), so
//! it runs on its own thread and reports back as a message; the view only
//! ever reads a cloned [`Snapshot`], never the locked session.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use iced::Task;
use iced::futures::channel::oneshot;

use pifbip_core::location::Location;
use pifbip_core::{FileStatus, LocationSpec, Outcome, Progress, SortSession, SshOptions};

/// How many upcoming files to download ahead for instant remote previews.
const PREFETCH_COUNT: usize = 3;

/// Shared handle to the running session. `Debug` is hand-written because
/// messages must be `Debug` and the session holds trait objects.
#[derive(Clone)]
pub struct SessionRef(Arc<Mutex<SortSession>>);

impl fmt::Debug for SessionRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionRef")
    }
}

impl SessionRef {
    pub fn new(session: SortSession) -> Self {
        Self(Arc::new(Mutex::new(session)))
    }

    pub fn lock(&self) -> Result<MutexGuard<'_, SortSession>, String> {
        self.0
            .lock()
            .map_err(|_| "session state was poisoned by a crashed worker; restart pifbip".into())
    }
}

/// Everything the views need, copied out of the session after each change.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// Shared with the session: names never change, so this is never copied.
    pub names: Arc<[String]>,
    pub statuses: Vec<FileStatus>,
    pub progress: Progress,
    /// Destination subfolders, recent first — the suggestion source.
    pub listing: Vec<String>,
    pub origin_label: String,
    pub destination_label: String,
}

impl Snapshot {
    pub fn of(session: &SortSession) -> Self {
        Self {
            names: session.file_names(),
            statuses: session.file_statuses(),
            progress: session.progress(),
            listing: session.subdir_listing(),
            origin_label: session.origin().label(),
            destination_label: session.destination().label(),
        }
    }

    pub fn is_done(&self) -> bool {
        self.progress.index >= self.progress.total
    }
}

/// A mutation of the session requested by the user.
#[derive(Debug, Clone)]
pub enum SessionOp {
    MoveTo(String),
    /// Move into a folder that must not exist yet (Ctrl+N).
    MoveToNew(String),
    Skip,
    Back,
}

pub type OpResult = Result<(Outcome, Snapshot), String>;
pub type RenameResult = Result<Snapshot, String>;
pub type OpenResult = Result<(SessionRef, Snapshot), String>;

/// Run `job` on a fresh OS thread and deliver its result as a task output.
pub fn off_thread<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Task<Result<T, String>> {
    let (sender, receiver) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = sender.send(job());
    });
    Task::future(async move {
        receiver
            .await
            .unwrap_or_else(|_| Err("background worker crashed".into()))
    })
}

/// Connect both locations and scan the origin.
pub fn open_session(
    origin: LocationSpec,
    destination: LocationSpec,
    depth: u16,
) -> Task<OpenResult> {
    off_thread(move || {
        let (origin, destination) =
            Location::open_pair(&origin, &destination, &SshOptions::default())
                .map_err(|e| e.to_string())?;
        let session = SortSession::open(origin, destination, depth).map_err(|e| e.to_string())?;
        let snapshot = Snapshot::of(&session);
        Ok((SessionRef::new(session), snapshot))
    })
}

/// Apply `op` on a background thread; see [`apply_op`].
pub fn run_op(session: SessionRef, op: SessionOp) -> Task<OpResult> {
    off_thread(move || apply_op(&session, op))
}

/// Apply `op` now (blocking) and return the outcome plus a fresh snapshot.
pub fn apply_op(session: &SessionRef, op: SessionOp) -> OpResult {
    let mut guard = session.lock()?;
    let outcome = match op {
        SessionOp::MoveTo(subfolder) => guard.move_to(&subfolder),
        SessionOp::MoveToNew(subfolder) => guard.move_to_new(&subfolder),
        SessionOp::Skip => guard.skip(),
        SessionOp::Back => guard.go_back(),
    };
    Ok((outcome, Snapshot::of(&guard)))
}

/// Rename on a background thread; see [`rename_now`].
pub fn rename_folder(session: SessionRef, old: String, new: String) -> Task<RenameResult> {
    off_thread(move || rename_now(&session, &old, &new))
}

/// Rename destination folder `old` to `new` now (blocking) and return a
/// fresh snapshot (the suggestion listing changes).
pub fn rename_now(session: &SessionRef, old: &str, new: &str) -> RenameResult {
    let mut guard = session.lock()?;
    guard.rename_subdir(old, new).map_err(|e| e.to_string())?;
    Ok(Snapshot::of(&guard))
}

/// Connect to a location and count what the setup screen's TEST button
/// reports: (files up to `depth`, immediate subfolders).
pub fn probe(spec: LocationSpec, depth: u16) -> Task<Result<(usize, usize), String>> {
    off_thread(move || {
        let location = Location::open(&spec, &SshOptions::default()).map_err(|e| e.to_string())?;
        let store = &location.store;
        let files = store
            .list_files(&location.root, depth)
            .map_err(|e| e.to_string())?;
        let folders = store
            .list_subdirs(&location.root)
            .map_err(|e| e.to_string())?;
        Ok((files.len(), folders.len()))
    })
}

/// Download the next few files into the remote cache so their previews open
/// instantly. Local stores return immediately; failures are ignored because
/// the real preview load reports them.
pub fn prefetch(session: SessionRef) -> Task<()> {
    off_thread(move || {
        let upcoming = session.lock()?.upcoming(PREFETCH_COUNT);
        for (store, path) in upcoming {
            let _ = store.fetch_local(&path);
        }
        Ok(())
    })
    .discard()
}
