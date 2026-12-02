//! Sorting screen (scratch 3.3): header with progress, file list on the left,
//! preview on the right, "MOVE TO" prompt with suggestions along the bottom.

use iced::widget::text::Wrapping;
use iced::widget::{
    Space, button, column, container, image, progress_bar, row, scrollable, stack, text, text_input,
};
use iced::{Alignment, ContentFit, Element, Length};

use pifbip_core::{FileStatus, Outcome};

use super::message::{Message, SortMsg};
use super::rename_view;
use super::sorting::{
    FILE_LIST_ID, PROMPT_ID, PreviewSlot, ROW_HEIGHT, Sorting, Status, VISIBLE_SUGGESTIONS,
};
use crate::i18n::Texts;
use crate::preview::PreviewBody;
use crate::theme;
use crate::widgets::{
    BODY_SIZE, LABEL_SIZE, body, caps_label, close_button, elide_start, key_hints, neutral_button,
    wordmark,
};

const LIST_WIDTH: f32 = 340.0;
const SCROLLBAR_GAP: f32 = 6.0;
/// Height of one suggestion row and of the status line. Both areas keep a
/// fixed height, so filtering never resizes the preview above them.
const PROMPT_ROW_HEIGHT: f32 = 22.0;
const PROGRESS_HEIGHT: f32 = 8.0;
/// Longest origin/destination label shown in the header before eliding.
const ROUTE_LABEL_CHARS: usize = 36;

pub fn view<'a>(sorting: &'a Sorting, t: &'static Texts) -> Element<'a, Message> {
    let panes = row![file_list(sorting, t), preview_pane(sorting, t)]
        .spacing(12)
        .height(Length::Fill);
    let screen = container(column![header(sorting, t), panes, prompt(sorting, t)].spacing(12))
        .padding(14)
        .style(theme::root);
    match &sorting.rename {
        Some(dialog) => stack![screen, rename_view::view(dialog, t)].into(),
        None => screen.into(),
    }
}

fn header<'a>(sorting: &'a Sorting, t: &'static Texts) -> Element<'a, Message> {
    let snap = &sorting.snapshot;
    let p = snap.progress;
    let route = text(format!(
        "{}  ──▶  {}",
        elide_start(&snap.origin_label, ROUTE_LABEL_CHARS),
        elide_start(&snap.destination_label, ROUTE_LABEL_CHARS)
    ))
    .size(BODY_SIZE)
    .color(theme::TEXT)
    .wrapping(Wrapping::None);
    // Clipped, so a long route can never draw over the counter beside it.
    let route = container(route).width(Length::Fill).clip(true);
    let position = text(format!("{} / {}", (p.index + 1).min(p.total), p.total))
        .font(theme::LABEL_FONT)
        .size(LABEL_SIZE)
        .color(theme::PRIMARY)
        .wrapping(Wrapping::None);
    let back = neutral_button(t.return_to_setup_button, Message::ToSetup);
    let top = row![back, wordmark(20.0), route, position, close_button()]
        .spacing(18)
        .align_y(Alignment::Center);

    let done = (p.moved + p.skipped) as f32;
    let bar = progress_bar(0.0..=p.total.max(1) as f32, done)
        .girth(PROGRESS_HEIGHT)
        .style(theme::progress);
    let counts = body((t.counts)(p.moved, p.skipped), theme::MUTED);
    column![
        top,
        row![bar, counts].spacing(14).align_y(Alignment::Center)
    ]
    .spacing(8)
    .into()
}

fn file_list<'a>(sorting: &'a Sorting, t: &'static Texts) -> Element<'a, Message> {
    let snap = &sorting.snapshot;
    let shown = sorting.visible_rows();
    let hidden_below = snap.names.len() - shown.end;
    // Spacers stand in for the rows that are not drawn, so the scrollbar and
    // offsets behave as if every row existed.
    let mut rows = column![row_spacer(shown.start)];
    for index in shown.clone() {
        rows = rows.push(file_row(
            &snap.names[index],
            snap.statuses[index],
            index == snap.progress.index,
            t,
        ));
    }
    rows = rows.push(row_spacer(hidden_below));
    let list = scrollable(rows)
        .id(FILE_LIST_ID)
        .height(Length::Fill)
        // Embedded scrollbar with a gap, so it never covers the status tags.
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().spacing(SCROLLBAR_GAP),
        ))
        .on_scroll(|viewport| {
            Message::Sort(SortMsg::ListScrolled {
                offset: viewport.absolute_offset().y,
                height: viewport.bounds().height,
            })
        });
    container(column![caps_label(t.files, theme::MUTED), list].spacing(10))
        .padding(10)
        .width(Length::Fixed(LIST_WIDTH))
        .height(Length::Fill)
        .style(theme::panel)
        .into()
}

fn row_spacer<'a>(rows: usize) -> Element<'a, Message> {
    Space::new()
        .width(Length::Fill)
        .height(Length::Fixed(rows as f32 * ROW_HEIGHT))
        .into()
}

fn file_row<'a>(
    name: &'a str,
    status: FileStatus,
    current: bool,
    t: &'static Texts,
) -> Element<'a, Message> {
    let (marker, name_color, tag) = match (current, status) {
        (true, _) => ("▶", theme::TEXT, ""),
        (false, FileStatus::Moved) => (" ", theme::MUTED, t.tag_moved),
        (false, FileStatus::Skipped) => (" ", theme::MUTED, t.tag_skipped),
        (false, FileStatus::Pending) => (" ", theme::TEXT, ""),
    };
    let line = row![
        text(marker)
            .size(BODY_SIZE)
            .color(theme::PRIMARY)
            .width(Length::Fixed(16.0)),
        text(name)
            .size(BODY_SIZE)
            .color(name_color)
            .width(Length::Fill),
        text(tag).size(BODY_SIZE).color(theme::MUTED),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    let cell = container(line)
        .padding([0, 6])
        .height(Length::Fixed(ROW_HEIGHT))
        .width(Length::Fill)
        .align_y(Alignment::Center);
    if current {
        cell.style(theme::current_row).into()
    } else {
        cell.into()
    }
}

fn preview_pane<'a>(sorting: &'a Sorting, t: &'static Texts) -> Element<'a, Message> {
    let (content, caption) = match &sorting.preview {
        PreviewSlot::Loading => (body(t.loading_preview, theme::MUTED), String::new()),
        PreviewSlot::Failed(reason) => (body(format!("✗ {reason}"), theme::PRIMARY), String::new()),
        PreviewSlot::Ready { preview, frame, .. } => (
            preview_body(&preview.body, frame.as_ref(), &preview.caption, t),
            preview.caption.clone(),
        ),
    };
    let stage = container(content)
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    container(
        column![stage, body(caption, theme::MUTED)]
            .spacing(8)
            .align_x(Alignment::Center),
    )
    .padding(12)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(theme::panel)
    .into()
}

fn preview_body<'a>(
    preview: &'a PreviewBody,
    frame: Option<&image::Handle>,
    caption: &str,
    t: &'static Texts,
) -> Element<'a, Message> {
    match preview {
        PreviewBody::Image(path) => fitted(image::Handle::from_path(path)),
        PreviewBody::Pdf(page) => fitted(page.clone()),
        PreviewBody::Video(_) => match frame {
            Some(frame) => fitted(frame.clone()),
            None => body(t.starting_video, theme::MUTED),
        },
        PreviewBody::Text(content) => scrollable(
            text(content.as_str())
                .font(theme::BODY_FONT)
                .size(BODY_SIZE),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into(),
        PreviewBody::Other => column![
            caps_label(t.no_preview, theme::MUTED),
            body(caption.to_string(), theme::TEXT)
        ]
        .spacing(12)
        .align_x(Alignment::Center)
        .into(),
    }
}

fn fitted<'a>(handle: image::Handle) -> Element<'a, Message> {
    image(handle)
        .content_fit(ContentFit::Contain)
        .filter_method(image::FilterMethod::Linear)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn prompt<'a>(sorting: &'a Sorting, t: &'static Texts) -> Element<'a, Message> {
    let input = text_input(t.prompt_placeholder, &sorting.input)
        .id(PROMPT_ID)
        .on_input(|value| Message::Sort(SortMsg::InputChanged(value)))
        .on_submit(Message::Sort(SortMsg::Submit))
        .size(BODY_SIZE)
        .padding([6, 10])
        .style(theme::input);
    let line = row![caps_label(t.move_to, theme::PRIMARY), input]
        .spacing(10)
        .align_y(Alignment::Center);

    let content = column![
        line,
        suggestions(sorting, t),
        status_line(&sorting.status, t),
        hints(t)
    ]
    .spacing(8);
    container(content)
        .padding(12)
        .width(Length::Fill)
        .style(theme::panel)
        .into()
}

fn suggestions<'a>(sorting: &'a Sorting, t: &'static Texts) -> Element<'a, Message> {
    let shown = sorting.suggestion_window();
    let mut list = column![];
    for index in shown.clone() {
        list = list.push(suggestion_row(
            &sorting.suggestions[index],
            index,
            index == sorting.selected,
        ));
    }
    let hidden = sorting.suggestions.len() - shown.len();
    if hidden > 0 {
        list = list.push(body((t.more_matches)(hidden), theme::MUTED));
    }
    // Room for every visible row plus the "more" line, whatever is shown.
    let height = (VISIBLE_SUGGESTIONS + 1) as f32 * PROMPT_ROW_HEIGHT;
    container(list).height(Length::Fixed(height)).into()
}

fn suggestion_row(name: &str, index: usize, selected: bool) -> Element<'_, Message> {
    let marker = if selected { "▌" } else { " " };
    button(row![text(marker).color(theme::PRIMARY), text(name)].spacing(6))
        .on_press(Message::Sort(SortMsg::Pick(index)))
        .padding([0, 8])
        .height(Length::Fixed(PROMPT_ROW_HEIGHT))
        .width(Length::Fill)
        .style(theme::suggestion(selected))
        .into()
}

fn status_line<'a>(status: &'a Status, t: &'static Texts) -> Element<'a, Message> {
    // At least one row tall so short states never shift the layout, but
    // free to grow: errors can wrap and must stay readable.
    row![
        Space::new().height(Length::Fixed(PROMPT_ROW_HEIGHT)),
        status_text(status, t)
    ]
    .into()
}

fn status_text<'a>(status: &'a Status, t: &'static Texts) -> Element<'a, Message> {
    match status {
        Status::Idle | Status::Done(Outcome::Done) => {
            Space::new().height(Length::Fixed(4.0)).into()
        }
        Status::Working => body(t.working, theme::TEXT),
        Status::Done(Outcome::MoveError(reason)) | Status::Failed(reason) => {
            body(format!("✗ {reason}"), theme::PRIMARY)
        }
        Status::Done(outcome) => body(outcome_text(outcome, t), theme::TEXT),
        Status::NothingToRename => body(t.nothing_to_rename, theme::PRIMARY),
        Status::NoMatchingFolder => body(t.no_matching_folder, theme::PRIMARY),
        Status::NewFolderUnnamed => body(t.new_folder_unnamed, theme::PRIMARY),
        Status::FolderExists(name) => body((t.folder_exists)(name), theme::PRIMARY),
        Status::Renamed { from, to } => body((t.renamed)(from, to), theme::TEXT),
    }
}

/// What a finished operation says, e.g. `moved ▶ photos/a.jpg`.
fn outcome_text(outcome: &Outcome, t: &'static Texts) -> String {
    match outcome {
        Outcome::Moved {
            subfolder,
            dest_name,
        } => (t.moved_to)(subfolder, dest_name),
        Outcome::Skipped => t.skipped.to_string(),
        Outcome::Undone => t.undone.to_string(),
        Outcome::AtStart => t.at_start.to_string(),
        Outcome::MoveError(reason) => reason.clone(),
        Outcome::Done => String::new(),
    }
}

fn hints<'a>(t: &'static Texts) -> Element<'a, Message> {
    key_hints(
        &[
            ("ENTER", t.hint_move),
            ("CTRL+N", t.hint_new_folder),
            ("TAB", t.hint_complete),
            ("↑↓", t.hint_select),
            ("CTRL+SPACE|→", t.hint_skip),
            ("CTRL+Z|←", t.hint_back),
            ("CTRL+R", t.hint_rename),
            ("ESC", t.hint_return_to_setup),
        ],
        t,
    )
}
