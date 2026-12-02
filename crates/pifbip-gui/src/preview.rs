//! Loading the preview for the current file. Runs off the UI thread because a
//! remote file must be downloaded first and PDFs are rendered by `pdftoppm`.

use std::path::{Path, PathBuf};

use iced::Task;
use iced::widget::image;

use pifbip_core::{
    FileKind, detect_kind, file_name, format_size, mime_label, read_text_head, render_pdf_page,
};

use crate::worker::{SessionRef, off_thread};

/// What the preview pane shows, already prepared for drawing.
#[derive(Debug, Clone)]
pub enum PreviewBody {
    Image(PathBuf),
    /// Rendered first page, held in memory (the temp PNG is deleted at once).
    Pdf(image::Handle),
    Text(String),
    Video(PathBuf),
    /// No visual preview; the caption carries the details.
    Other,
}

/// A prepared preview plus its caption: `a.jpg · image/jpeg · 2.1 MB`.
#[derive(Debug, Clone)]
pub struct Preview {
    pub caption: String,
    pub body: PreviewBody,
}

pub type PreviewResult = Result<Preview, String>;

/// Fetch (download if remote) and prepare the preview of file `index`.
pub fn load(session: SessionRef, index: usize) -> Task<PreviewResult> {
    off_thread(move || {
        // Hold the lock only to read where the file is, not during the download.
        let source = session.lock()?.source_at(index);
        let (store, path) = source.ok_or("file is no longer in the session")?;
        let local = store
            .fetch_local(&path)
            .map_err(|e| format!("fetching '{}': {e}", store.display(&path)))?;
        Ok(prepare(&local))
    })
}

/// Build the preview of an already-local file (blocking: may run pdftoppm).
pub fn prepare(local: &Path) -> Preview {
    let body = match detect_kind(local) {
        FileKind::Image => PreviewBody::Image(local.to_path_buf()),
        FileKind::Pdf => pdf_page(local).map_or(PreviewBody::Other, PreviewBody::Pdf),
        FileKind::Text => PreviewBody::Text(
            read_text_head(local).unwrap_or_else(|e| format!("(cannot read file: {e})")),
        ),
        FileKind::Video => PreviewBody::Video(local.to_path_buf()),
        FileKind::Other => PreviewBody::Other,
    };
    Preview {
        caption: caption(local),
        body,
    }
}

/// First page of a PDF as an in-memory image; the rendered PNG is removed
/// right away, so no temp file outlives this call.
fn pdf_page(pdf: &Path) -> Option<image::Handle> {
    let png = render_pdf_page(pdf)?;
    let bytes = std::fs::read(&png);
    let _ = std::fs::remove_file(&png);
    bytes.ok().map(image::Handle::from_bytes)
}

fn caption(path: &Path) -> String {
    let size = path.metadata().map(|m| m.len()).unwrap_or(0);
    format!(
        "{} · {} · {}",
        file_name(path),
        mime_label(path),
        format_size(size)
    )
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

        let preview = prepare(&path);

        assert_eq!(preview.caption, "notes.txt · text/plain · 5 B");
        assert!(matches!(preview.body, PreviewBody::Text(ref t) if t == "hello"));
    }

    #[test]
    fn unknown_binary_falls_back_to_other() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("blob.zzz");
        std::fs::write(&path, [0u8, 1, 2]).unwrap();
        assert!(matches!(prepare(&path).body, PreviewBody::Other));
    }
}
