//! The rename dialog: current name, an edit for the new one, and its keys.

use iced::Element;
use iced::widget::column;

use super::message::{Message, SortMsg};
use super::rename::{RENAME_INPUT_ID, RenameDialog};
use crate::i18n::Texts;
use crate::theme;
use crate::widgets::{body, caps_label, error_line, key_hints, modal, text_field};

pub fn view<'a>(dialog: &'a RenameDialog, t: &'static Texts) -> Element<'a, Message> {
    let input = text_field(
        RENAME_INPUT_ID,
        "",
        &dialog.input,
        |value| Message::Sort(SortMsg::RenameInput(value)),
        Message::Sort(SortMsg::SubmitRename),
    );
    let mut content = column![
        caps_label(t.rename_title, theme::PRIMARY),
        column![
            body(t.rename_current, theme::MUTED),
            body(dialog.current.as_str(), theme::TEXT)
        ]
        .spacing(4),
        column![body(t.rename_new, theme::MUTED), input].spacing(6),
    ]
    .spacing(16);
    if let Some(reason) = &dialog.error {
        content = content.push(error_line(reason));
    }
    let hints = key_hints(
        &[("ENTER", t.hint_confirm_rename), ("ESC", t.hint_cancel)],
        t,
    );
    modal(content.push(hints).into(), false)
}
