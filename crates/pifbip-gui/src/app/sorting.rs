//! Sorting screen state: the file list, the "move to" prompt with fuzzy
//! suggestions, and the preview of the current file.

use std::ops::Range;

use iced::Task;
use iced::widget::{Id, image, operation, scrollable::AbsoluteOffset};

use pifbip_core::Outcome;
use pifbip_core::suggest::rank_subdirs;

use super::message::{KeyPress, Message, SortMsg};
use crate::preview::{self, PreviewBody, PreviewResult};
use crate::video::{VIDEO_H, VIDEO_W, VideoStream};
use crate::worker::{self, OpResult, SessionOp, SessionRef, Snapshot};

/// Fixed height of a file-list row, so the list can be scrolled by index.
pub const ROW_HEIGHT: f32 = 24.0;
/// Rows kept visible above the current file when auto-scrolling.
const ROWS_ABOVE_CURRENT: f32 = 3.0;
/// Rows drawn beyond the visible ones on each side, so scrolling never
/// reveals blank space before the next redraw.
const LIST_OVERSCAN: usize = 20;
/// Assumed list height until the first scroll report arrives.
const DEFAULT_LIST_HEIGHT: f32 = 800.0;

pub const FILE_LIST_ID: Id = Id::new("file-list");
pub const PROMPT_ID: Id = Id::new("move-to-input");

/// One-line feedback under the prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Idle,
    Info(String),
    Error(String),
}

pub enum PreviewSlot {
    Loading,
    Ready(preview::Preview),
    Failed(String),
}

pub struct Sorting {
    pub session: SessionRef,
    pub snapshot: Snapshot,
    pub input: String,
    pub suggestions: Vec<String>,
    pub selected: usize,
    pub status: Status,
    /// A session operation is running; new ones are ignored until it ends.
    pub busy: bool,
    pub preview: PreviewSlot,
    video: Option<VideoStream>,
    pub frame: Option<image::Handle>,
    /// File-list scroll offset and visible height (px), to draw only the
    /// rows in view: thousands of rows would otherwise be laid out per frame.
    list_offset: f32,
    list_height: f32,
}

impl Sorting {
    pub fn start(session: SessionRef, snapshot: Snapshot) -> (Self, Task<Message>) {
        let mut sorting = Self {
            session,
            snapshot,
            input: String::new(),
            suggestions: Vec::new(),
            selected: 0,
            status: Status::Idle,
            busy: false,
            preview: PreviewSlot::Loading,
            video: None,
            frame: None,
            list_offset: 0.0,
            list_height: DEFAULT_LIST_HEIGHT,
        };
        let task = sorting.after_change();
        (sorting, task)
    }

    pub fn plays_video(&self) -> bool {
        self.video.is_some()
    }

    pub fn update(&mut self, message: SortMsg) -> Task<Message> {
        match message {
            SortMsg::InputChanged(text) => self.set_input(text),
            SortMsg::Submit => return self.submit(),
            SortMsg::Back => return self.request(SessionOp::Back),
            SortMsg::Pick(index) => return self.pick(index),
            SortMsg::OpDone(result) => return self.apply(result),
            SortMsg::PreviewLoaded(result) => self.show_preview(result),
            SortMsg::VideoTick => self.pull_video_frame(),
            SortMsg::ListScrolled { offset, height } => {
                self.list_offset = offset;
                self.list_height = height;
            }
        }
        Task::none()
    }

    pub fn on_key(&mut self, key: KeyPress) -> Task<Message> {
        match key {
            KeyPress::Up => self.selected = self.selected.saturating_sub(1),
            KeyPress::Down => self.select_next(),
            KeyPress::Tab => return self.pick(self.selected),
            KeyPress::Left if self.input.is_empty() => return self.request(SessionOp::Back),
            KeyPress::Right if self.input.is_empty() => return self.request(SessionOp::Skip),
            KeyPress::CtrlS => return self.request(SessionOp::Skip),
            KeyPress::CtrlZ => return self.request(SessionOp::Back),
            _ => {}
        }
        Task::none()
    }

    fn select_next(&mut self) {
        if self.selected + 1 < self.suggestions.len() {
            self.selected += 1;
        }
    }

    fn set_input(&mut self, text: String) {
        self.input = text;
        self.selected = 0;
        self.suggestions = rank_subdirs(self.snapshot.listing.clone(), &self.input);
    }

    /// Put suggestion `index` into the prompt (Tab or click).
    fn pick(&mut self, index: usize) -> Task<Message> {
        if let Some(choice) = self.suggestions.get(index).cloned() {
            self.set_input(choice);
        }
        Task::batch([
            operation::focus(PROMPT_ID),
            operation::move_cursor_to_end(PROMPT_ID),
        ])
    }

    fn submit(&mut self) -> Task<Message> {
        let subfolder = self.input.trim().to_string();
        if subfolder.is_empty() {
            return self.request(SessionOp::Skip);
        }
        self.request(SessionOp::MoveTo(subfolder))
    }

    fn request(&mut self, op: SessionOp) -> Task<Message> {
        if self.busy {
            return Task::none();
        }
        self.busy = true;
        self.status = Status::Info("working…".into());
        worker::run_op(self.session.clone(), op)
            .map(|result| Message::Sort(SortMsg::OpDone(result)))
    }

    fn apply(&mut self, result: OpResult) -> Task<Message> {
        self.busy = false;
        match result {
            Ok((outcome, snapshot)) => {
                self.status = describe(&outcome);
                self.snapshot = snapshot;
                self.after_change()
            }
            Err(reason) => {
                self.status = Status::Error(reason);
                Task::none()
            }
        }
    }

    /// Reset the prompt and load the new current file's preview.
    fn after_change(&mut self) -> Task<Message> {
        self.set_input(String::new());
        self.clear_preview();
        if self.snapshot.is_done() {
            return Task::none();
        }
        let session = self.session.clone();
        Task::batch([
            preview::load_current(session.clone())
                .map(|r| Message::Sort(SortMsg::PreviewLoaded(r))),
            worker::prefetch(session).discard(),
            self.scroll_to_current(),
            operation::focus(PROMPT_ID),
        ])
    }

    fn scroll_to_current(&mut self) -> Task<Message> {
        let rows_above = (self.snapshot.progress.index as f32 - ROWS_ABOVE_CURRENT).max(0.0);
        // Track the target ourselves: a programmatic scroll is not guaranteed
        // to report back, and the drawn rows must follow it immediately.
        self.list_offset = rows_above * ROW_HEIGHT;
        operation::scroll_to(
            FILE_LIST_ID,
            AbsoluteOffset {
                x: None,
                y: Some(self.list_offset),
            },
        )
    }

    /// Indices of the file-list rows to draw: the visible ones plus
    /// [`LIST_OVERSCAN`] on each side.
    ///
    /// ```ignore
    /// // 1000 files, scrolled to row 500, 10 rows tall → rows 480..530
    /// ```
    pub fn visible_rows(&self) -> Range<usize> {
        let total = self.snapshot.names.len();
        let max_offset = (total as f32 * ROW_HEIGHT - self.list_height).max(0.0);
        let offset = self.list_offset.clamp(0.0, max_offset);
        let first = ((offset / ROW_HEIGHT) as usize).saturating_sub(LIST_OVERSCAN);
        let shown = (self.list_height / ROW_HEIGHT).ceil() as usize + 2 * LIST_OVERSCAN;
        first.min(total)..(first + shown).min(total)
    }

    fn clear_preview(&mut self) {
        if let PreviewSlot::Ready(old) = &self.preview {
            old.release();
        }
        self.preview = PreviewSlot::Loading;
        self.video = None; // Drop signals the decoder thread to stop.
        self.frame = None;
    }

    fn show_preview(&mut self, result: PreviewResult) {
        let current = self.snapshot.progress.index;
        let preview = match result {
            Ok(preview) => preview,
            // A failure for a file the user already left must not replace
            // the current file's preview.
            Err(error) if error.index.is_some_and(|index| index != current) => return,
            Err(error) => {
                self.preview = PreviewSlot::Failed(error.reason);
                return;
            }
        };
        // The user may have moved on while this file was downloading.
        if preview.index != current {
            preview.release();
            return;
        }
        if let PreviewBody::Video(path) = &preview.body {
            self.video = Some(VideoStream::start(path.clone()));
        }
        self.preview = PreviewSlot::Ready(preview);
    }

    fn pull_video_frame(&mut self) {
        let Some(rgb) = self.video.as_ref().and_then(VideoStream::take_frame) else {
            return;
        };
        self.frame = Some(rgb_to_handle(&rgb));
    }
}

impl Drop for Sorting {
    fn drop(&mut self) {
        self.clear_preview();
    }
}

fn describe(outcome: &Outcome) -> Status {
    match outcome {
        Outcome::Moved {
            subfolder,
            dest_name,
        } => Status::Info(format!("moved ▶ {subfolder}/{dest_name}")),
        Outcome::Skipped => Status::Info("skipped".into()),
        Outcome::Undone => Status::Info("undone".into()),
        Outcome::MoveError(e) => Status::Error(e.clone()),
        Outcome::AtStart => Status::Info("already at the first file".into()),
        Outcome::Done => Status::Idle,
    }
}

fn rgb_to_handle(rgb: &[u8]) -> image::Handle {
    let mut rgba = Vec::with_capacity(rgb.len() / 3 * 4);
    for pixel in rgb.chunks_exact(3) {
        rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
    }
    image::Handle::from_rgba(VIDEO_W as u32, VIDEO_H as u32, rgba)
}
