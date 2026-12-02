//! Language screen, shown first at every start: two 8-bit flags, the
//! remembered language highlighted so Enter continues straight away.

use iced::widget::{button, column, container, row};
use iced::{Alignment, Element, Length};

use super::message::Message;
use crate::i18n::Lang;
use crate::theme;
use crate::widgets::{caps_label, flag, key_hints, with_close_bar, wordmark};

const FLAG_HEIGHT: f32 = 108.0;

/// The screen, worded in the highlighted language.
pub fn view<'a>(highlighted: Lang) -> Element<'a, Message> {
    let t = highlighted.texts();
    let cards = Lang::ALL
        .into_iter()
        .fold(row![].spacing(40), |cards, lang| {
            cards.push(card(lang, lang == highlighted))
        });
    let content = column![
        wordmark(44.0),
        caps_label(t.choose_language, theme::PRIMARY),
        cards,
        key_hints(&[("←|→", t.hint_switch), ("ENTER", t.hint_confirm)], t),
    ]
    .spacing(36)
    .align_x(Alignment::Center);
    let centered = container(content)
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    container(with_close_bar(centered.into()))
        .padding(14)
        .style(theme::root)
        .into()
}

/// One flag with the language's own name under it; a click picks it.
fn card<'a>(lang: Lang, highlighted: bool) -> Element<'a, Message> {
    let name_color = if highlighted {
        theme::PRIMARY
    } else {
        theme::TEXT
    };
    let face = column![
        flag(lang, FLAG_HEIGHT),
        caps_label(lang.texts().language_name, name_color)
    ]
    .spacing(16)
    .align_x(Alignment::Center);
    button(face)
        .padding(20)
        .on_press(Message::PickLanguage(lang))
        .style(theme::card(highlighted))
        .into()
}
