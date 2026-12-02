//! Sorting screen state: the file list, the "move to" prompt with fuzzy
//! suggestions, and the preview of the current file.

use std::ops::Range;

use iced::Task;
use iced::widget::{Id, image, operation, scrollable::AbsoluteOffset};

use pifbip_core::Outcome;
use pifbip_core::suggest::rank_subdirs;

use super::message::{KeyPress, Message, SortMsg};
use super::rename::{RENAME_INPUT_ID, RenameDialog};
use crate::preview::{self, Preview, PreviewBody, PreviewResult};
use crate::video::VideoStream;
use crate::worker::{self, OpResult, RenameResult, SessionOp, SessionRef, Snapshot};

/// Fixed height of a file-list row, so the list can be scrolled by index.
pub const ROW_HEIGHT: f32 = 24.0;
/// Rows kept visible above the current file when auto-scrolling.
const ROWS_ABOVE_CURRENT: f32 = 3.0;
/// Rows drawn beyond the visible ones on each side, so scrolling never
/// reveals blank space before the next redraw.
const LIST_OVERSCAN: usize = 20;
/// Suggestions shown at once; the window scrolls to keep the selection in it.
pub const VISIBLE_SUGGESTIONS: usize = 5;
/// Assumed list height until the first scroll report arrives.
const DEFAULT_LIST_HEIGHT: f32 = 800.0;

pub const FILE_LIST_ID: Id = Id::new("file-list");
pub const PROMPT_ID: Id = Id::new("move-to-input");

/// One-line feedback under the prompt. It records what happened, not the
/// words, so the view can say it in the chosen language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Idle,
    Working,
    Done(Outcome),
    /// Enter with no existing folder listed for the typed text.
    NoMatchingFolder,
    /// Ctrl+N with nothing typed.
    NewFolderUnnamed,
    /// Ctrl+R with no existing folder selected.
    NothingToRename,
    Renamed {
        from: String,
        to: String,
    },
    /// The operation could not run at all (e.g. a crashed worker).
    Failed(String),
}

pub enum PreviewSlot {
    Loading,
    /// A ready preview; videos also own their decoder and latest frame, so
    /// replacing the slot stops playback.
    Ready {
        preview: Preview,
        video: Option<VideoStream>,
        frame: Option<image::Handle>,
    },
    Failed(String),
}

pub struct Sorting {
    pub session: SessionRef,
    pub snapshot: Snapshot,
    pub input: String,
    pub suggestions: Vec<String>,
    pub selected: usize,
    pub status: Status,
    /// A session operation (or a rename) is running; new ones are ignored
    /// until it ends, and the rename dialog is frozen.
    pub busy: bool,
    pub preview: PreviewSlot,
    /// The Ctrl+R dialog, while open; it takes every key.
    pub rename: Option<RenameDialog>,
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
            rename: None,
            list_offset: 0.0,
            list_height: DEFAULT_LIST_HEIGHT,
        };
        let task = sorting.after_change();
        (sorting, task)
    }

    /// A dialog is open and takes every key, Esc included (it closes the
    /// dialog instead of leaving the screen).
    pub fn has_dialog(&self) -> bool {
        self.rename.is_some()
    }

    pub fn plays_video(&self) -> bool {
        matches!(self.preview, PreviewSlot::Ready { video: Some(_), .. })
    }

    pub fn update(&mut self, message: SortMsg) -> Task<Message> {
        match message {
            SortMsg::InputChanged(text) => return self.edit_prompt(text),
            SortMsg::Submit => return self.submit(),
            SortMsg::Back => return self.request(SessionOp::Back),
            SortMsg::Pick(index) => return self.pick(index),
            SortMsg::OpDone(result) => return self.apply(result),
            SortMsg::PreviewLoaded(index, result) => self.show_preview(index, result),
            SortMsg::VideoTick => self.pull_video_frame(),
            SortMsg::ListScrolled { offset, height } => {
                self.list_offset = offset;
                self.list_height = height;
            }
            SortMsg::RenameInput(text) => self.edit_rename(text),
            SortMsg::SubmitRename => return self.submit_rename(),
            SortMsg::Renamed(result) => return self.renamed(result),
        }
        Task::none()
    }

    pub fn on_key(&mut self, key: KeyPress) -> Task<Message> {
        if self.rename.is_some() {
            return self.on_rename_key(key);
        }
        match key {
            KeyPress::Up => self.selected = self.selected.saturating_sub(1),
            KeyPress::Down => self.select_next(),
            KeyPress::Tab => return self.pick(self.selected),
            KeyPress::Left if self.input.is_empty() => return self.request(SessionOp::Back),
            KeyPress::Right if self.input.is_empty() => return self.request(SessionOp::Skip),
            KeyPress::CtrlN => return self.create_typed_folder(),
            KeyPress::CtrlZ => return self.request(SessionOp::Back),
            KeyPress::CtrlR => return self.open_rename(),
            KeyPress::Letter(c) => return self.type_into_prompt(c),
            _ => {}
        }
        Task::none()
    }

    /// Typing always lands in MOVE TO: a character typed while the prompt
    /// lost focus (e.g. after a click elsewhere) is appended to it and the
    /// prompt takes focus again.
    fn type_into_prompt(&mut self, typed: char) -> Task<Message> {
        let edit = self.edit_prompt(format!("{}{typed}", self.input));
        Task::batch([edit, focus_end(PROMPT_ID)])
    }

    /// Every edit of MOVE TO. Space on an empty prompt skips the file instead
    /// of typing: no folder name starts with a space.
    fn edit_prompt(&mut self, text: String) -> Task<Message> {
        if self.input.is_empty() && text == " " {
            return self.request(SessionOp::Skip);
        }
        self.set_input(text);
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
        self.suggestions = rank_subdirs(&self.snapshot.listing, &self.input);
    }

    /// Put suggestion `index` into the prompt (Tab or click).
    fn pick(&mut self, index: usize) -> Task<Message> {
        if let Some(choice) = self.suggestions.get(index).cloned() {
            self.set_input(choice);
        }
        focus_end(PROMPT_ID)
    }

    /// Enter: move to the selected existing folder. On a new file the
    /// previous folder is listed first, so Enter alone repeats the last move.
    fn submit(&mut self) -> Task<Message> {
        let Some(folder) = self.selected_folder() else {
            self.status = Status::NoMatchingFolder;
            return Task::none();
        };
        self.request(SessionOp::MoveTo(folder))
    }

    /// Ctrl+N: create the typed folder and move there. Refused when nothing
    /// is typed; the session refuses a folder that already exists.
    fn create_typed_folder(&mut self) -> Task<Message> {
        let typed = self.input.trim().to_string();
        if typed.is_empty() {
            self.status = Status::NewFolderUnnamed;
            return Task::none();
        }
        self.request(SessionOp::MoveToNew(typed))
    }

    fn request(&mut self, op: SessionOp) -> Task<Message> {
        if self.busy {
            return Task::none();
        }
        self.busy = true;
        self.status = Status::Working;
        worker::run_op(self.session.clone(), op)
            .map(|result| Message::Sort(SortMsg::OpDone(result)))
    }

    fn apply(&mut self, result: OpResult) -> Task<Message> {
        self.busy = false;
        match result {
            Ok((outcome, snapshot)) => {
                // A refused or failed move stays on the same file: keep the
                // typed text so it can be fixed instead of retyped.
                let stayed = matches!(outcome, Outcome::FolderExists(_) | Outcome::MoveError(_));
                self.status = Status::Done(outcome);
                self.snapshot = snapshot;
                if stayed {
                    let typed = std::mem::take(&mut self.input);
                    self.set_input(typed);
                    return focus_end(PROMPT_ID);
                }
                self.after_change()
            }
            Err(reason) => {
                self.status = Status::Failed(reason);
                Task::none()
            }
        }
    }

    /// Reset the prompt and load the new current file's preview.
    fn after_change(&mut self) -> Task<Message> {
        self.set_input(String::new());
        self.preview = PreviewSlot::Loading;
        if self.snapshot.is_done() {
            return Task::none();
        }
        let session = self.session.clone();
        let index = self.snapshot.progress.index;
        Task::batch([
            preview::load(session.clone(), index)
                .map(move |r| Message::Sort(SortMsg::PreviewLoaded(index, r))),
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

    /// Keys while the rename dialog is open.
    fn on_rename_key(&mut self, key: KeyPress) -> Task<Message> {
        if self.busy {
            // Frozen while renaming: closing or editing now would lose track
            // of the result.
            return Task::none();
        }
        match key {
            KeyPress::Escape => self.close_rename(),
            // Normally the input submits; this covers an unfocused input. A
            // second submit from the same key press is ignored as pending.
            KeyPress::Enter => self.submit_rename(),
            KeyPress::Letter(typed) => {
                // Typing lands in the dialog even if its input lost focus.
                let text = self.rename.as_ref().map(|d| format!("{}{typed}", d.input));
                self.edit_rename(text.unwrap_or_default());
                focus_end(RENAME_INPUT_ID)
            }
            _ => Task::none(),
        }
    }

    /// The highlighted suggestion, what Enter and Ctrl+R act on. Suggestions
    /// only list folders that already exist in the destination.
    fn selected_folder(&self) -> Option<String> {
        self.suggestions.get(self.selected).cloned()
    }

    fn open_rename(&mut self) -> Task<Message> {
        if self.busy {
            return Task::none();
        }
        let Some(current) = self.selected_folder() else {
            self.status = Status::NothingToRename;
            return Task::none();
        };
        self.rename = Some(RenameDialog::open(current));
        focus_end(RENAME_INPUT_ID)
    }

    fn edit_rename(&mut self, text: String) {
        if self.busy {
            return;
        }
        if let Some(dialog) = &mut self.rename {
            dialog.input = text;
            dialog.error = None;
        }
    }

    fn submit_rename(&mut self) -> Task<Message> {
        let Some(dialog) = &mut self.rename else {
            return Task::none();
        };
        if self.busy {
            return Task::none();
        }
        let Some(new) = dialog.wanted() else {
            return self.close_rename();
        };
        self.busy = true;
        worker::rename_folder(self.session.clone(), dialog.current.clone(), new)
            .map(|result| Message::Sort(SortMsg::Renamed(result)))
    }

    fn renamed(&mut self, result: RenameResult) -> Task<Message> {
        self.busy = false;
        let Some(dialog) = &mut self.rename else {
            return Task::none();
        };
        let snapshot = match result {
            Ok(snapshot) => snapshot,
            Err(reason) => {
                dialog.error = Some(reason);
                return focus_end(RENAME_INPUT_ID);
            }
        };
        // The dialog was frozen while renaming, so its text is what was sent.
        let (from, to) = (dialog.current.clone(), dialog.input.trim().to_string());
        self.snapshot = snapshot;
        // A prompt that named the old folder now names the new one; either
        // way the suggestions are re-ranked against the new listing.
        let input = if self.input.trim() == from {
            to.clone()
        } else {
            std::mem::take(&mut self.input)
        };
        self.set_input(input);
        self.status = Status::Renamed { from, to };
        self.close_rename()
    }

    fn close_rename(&mut self) -> Task<Message> {
        self.rename = None;
        focus_end(PROMPT_ID)
    }

    /// Indices of the suggestions to show: [`VISIBLE_SUGGESTIONS`] of them,
    /// scrolled just enough to keep the selected one in view.
    ///
    /// ```ignore
    /// // 12 suggestions, 7th selected → rows 2..7
    /// ```
    pub fn suggestion_window(&self) -> Range<usize> {
        let total = self.suggestions.len();
        let first = (self.selected + 1).saturating_sub(VISIBLE_SUGGESTIONS);
        first..(first + VISIBLE_SUGGESTIONS).min(total)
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

    fn show_preview(&mut self, index: usize, result: PreviewResult) {
        // The user may have moved on while this file was downloading.
        if index != self.snapshot.progress.index {
            return;
        }
        self.preview = match result {
            Ok(preview) => {
                let video = match &preview.body {
                    PreviewBody::Video(path) => Some(VideoStream::start(path.clone())),
                    _ => None,
                };
                PreviewSlot::Ready {
                    preview,
                    video,
                    frame: None,
                }
            }
            Err(reason) => PreviewSlot::Failed(reason),
        };
    }

    fn pull_video_frame(&mut self) {
        let PreviewSlot::Ready {
            video: Some(video),
            frame,
            ..
        } = &mut self.preview
        else {
            return;
        };
        if let Some(latest) = video.take_frame() {
            *frame = Some(latest);
        }
    }
}

/// Focus the text input `id` with the cursor after its text.
fn focus_end(id: Id) -> Task<Message> {
    Task::batch([
        operation::focus(id.clone()),
        operation::move_cursor_to_end(id),
    ])
}
