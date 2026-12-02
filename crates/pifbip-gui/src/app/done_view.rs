//! Done screen (scratch 3.4): totals plus BACK / NEW SESSION / QUIT.

use iced::widget::{Space, column, container, row};
use iced::{Alignment, Element, Length};

use super::message::{Message, SortMsg};
use crate::i18n::Texts;
use crate::theme;
use crate::widgets::{body, caps_label, neutral_button, primary_button, with_close_bar};
use crate::worker::Snapshot;

pub fn view<'a>(snapshot: &Snapshot, t: &'static Texts) -> Element<'a, Message> {
    let p = snapshot.progress;
    let stats = column![
        stat_line(t.stat_moved, p.moved),
        stat_line(t.stat_skipped, p.skipped),
        stat_line(t.stat_total, p.total),
    ]
    .spacing(6);
    let actions = row![
        neutral_button(t.done_back, Message::Sort(SortMsg::Back)),
        neutral_button(t.new_session, Message::ToSetup),
        primary_button(t.quit, Message::Quit),
    ]
    .spacing(16);
    let content = column![
        caps_label(t.all_sorted, theme::PRIMARY),
        Space::new().height(Length::Fixed(8.0)),
        stats,
        Space::new().height(Length::Fixed(8.0)),
        actions,
    ]
    .spacing(18)
    .align_x(Alignment::Center);
    let centered = container(content)
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    container(with_close_bar(centered.into()))
        .padding(14)
        .style(theme::root)
        .into()
}

/// `moved ........... 211` with dot leaders, the body font is monospaced.
fn stat_line<'a>(label: &str, value: usize) -> Element<'a, Message> {
    const WIDTH: usize = 24;
    let number = value.to_string();
    let dots = ".".repeat(WIDTH.saturating_sub(label.chars().count() + number.len() + 2));
    body(format!("{label} {dots} {number}"), theme::TEXT)
}
