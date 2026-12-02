//! Shared core for pifbip — the file-sorting engine and media pipelines used by
//! both `pifbip-cli` (terminal) and `pifbip-gui` (iced desktop) front-ends.
//!
//! This crate carries no UI dependencies: it owns file operations, local and
//! SSH [`location`]s, file-type detection, the PDF/video preview pipelines
//! (shelling out to `pdftoppm` / `ffmpeg`), and the [`SortSession`] state
//! machine that drives the preview → choose-folder → move/skip/undo workflow.

pub mod files;
pub mod kind;
pub mod location;
pub mod paths;
pub mod pdf;
pub mod session;
pub mod suggest;
mod tools;
pub mod video;

#[cfg(test)]
mod test_support;

pub use files::{collect_files, file_name, format_size, move_file, read_text_head};
pub use kind::{FileKind, detect_kind, mime_label};
pub use location::{Location, LocationSpec, SshOptions};
pub use pdf::render_pdf_page;
pub use session::{FileStatus, Outcome, Progress, SortSession};
pub use video::{FrameSize, read_frame, spawn_ffmpeg};
