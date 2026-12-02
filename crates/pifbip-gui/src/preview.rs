//! Loading the preview for the current file. Runs off the UI thread because a
//! remote file must be downloaded first and PDFs are rendered by `pdftoppm`.

use std::io::Read;
use std::path::{Path, PathBuf};

use iced::Task;

use pifbip_core::{FileKind, detect_kind, format_size, render_pdf_page};

use crate::worker::{SessionRef, off_thread};

const TEXT_PREVIEW_BYTES: u64 = 64 * 1024;

/// What the preview pane shows, already prepared for drawing.
#[derive(Debug, Clone)]
pub enum PreviewBody {
    Image(PathBuf),
    /// Rendered first page; a temp PNG owned by the preview (deleted on swap).
    Pdf(PathBuf),
    Text(String),
    Video(PathBuf),
    /// No visual preview; the caption carries the details.
    Other,
}

/// Caption facts shown under every preview: `a.jpg · image/jpeg · 2.1 MB`.
#[derive(Debug, Clone)]
pub struct Preview {
    /// Index of the file this preview belongs to, to drop stale results.
    pub index: usize,
    pub caption: String,
    pub body: PreviewBody,
}

impl Preview {
    /// Delete temp files this preview owns.
    pub fn release(&self) {
        if let PreviewBody::Pdf(png) = &self.body {
            let _ = std::fs::remove_file(png);
        }
    }
}

/// A preview that could not be loaded. `index` names the file it was for, so
/// a failure that arrives after the user moved on can be ignored; `None` means
/// the current file itself was unknown.
#[derive(Debug, Clone)]
pub struct PreviewError {
    pub index: Option<usize>,
    pub reason: String,
}

pub type PreviewResult = Result<Preview, PreviewError>;

/// Fetch (download if remote) and prepare the current file's preview.
pub fn load_current(session: SessionRef) -> Task<PreviewResult> {
    off_thread(move || Ok(load(&session))).map(|outcome| match outcome {
        Ok(result) => result,
        Err(reason) => Err(PreviewError {
            index: None,
            reason,
        }),
    })
}

fn load(session: &SessionRef) -> PreviewResult {
    let unknown = |reason: String| PreviewError {
        index: None,
        reason,
    };
    // Hold the lock only to read where the file is, not during the download.
    let (index, source) = {
        let guard = session.lock().map_err(unknown)?;
        (guard.index(), guard.current_source())
    };
    let (store, path) = source.ok_or_else(|| unknown("no current file".into()))?;
    let local = store.fetch_local(&path).map_err(|e| PreviewError {
        index: Some(index),
        reason: format!("fetching '{}': {e}", store.display(&path)),
    })?;
    Ok(prepare(index, &local))
}

/// Build the preview of an already-local file (blocking: may run pdftoppm).
pub fn prepare(index: usize, local: &Path) -> Preview {
    let caption = caption(local);
    let body = match detect_kind(local) {
        FileKind::Image => PreviewBody::Image(local.to_path_buf()),
        FileKind::Pdf => render_pdf_page(local).map_or(PreviewBody::Other, PreviewBody::Pdf),
        FileKind::Text => PreviewBody::Text(read_text(local)),
        FileKind::Video => PreviewBody::Video(local.to_path_buf()),
        FileKind::Other => PreviewBody::Other,
    };
    Preview {
        index,
        caption,
        body,
    }
}

fn caption(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let size = path.metadata().map(|m| m.len()).unwrap_or(0);
    let mime = mime_guess::from_path(path)
        .first()
        .map_or_else(|| "unknown type".to_string(), |m| m.to_string());
    format!("{name} · {mime} · {}", format_size(size))
}

fn read_text(path: &Path) -> String {
    let mut buffer = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|file| file.take(TEXT_PREVIEW_BYTES).read_to_end(&mut buffer));
    match read {
        Ok(_) => String::from_utf8_lossy(&buffer).into_owned(),
        Err(e) => format!("(cannot read file: {e})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn text_file_becomes_text_preview_with_caption() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        std::fs::write(&path, "hello").unwrap();

        let preview = prepare(4, &path);

        assert_eq!(preview.index, 4);
        assert_eq!(preview.caption, "notes.txt · text/plain · 5 B");
        assert!(matches!(preview.body, PreviewBody::Text(ref t) if t == "hello"));
    }

    #[test]
    fn unknown_binary_falls_back_to_other() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("blob.zzz");
        std::fs::write(&path, [0u8, 1, 2]).unwrap();
        assert!(matches!(prepare(0, &path).body, PreviewBody::Other));
    }
}
