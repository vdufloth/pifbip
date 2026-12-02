//! Small view building blocks shared by every screen, so the 8-bit styling
//! is applied consistently.

use iced::widget::{
    Id, Space, button, center, column, container, opaque, row, svg, text, text_input,
};
use iced::{Alignment, Color, Element, Length};

use crate::app::message::Message;
use crate::i18n::{Lang, Texts};
use crate::theme;

const WORDMARK_SVG: &[u8] = include_bytes!("../assets/pifbip-wordmark.svg");
const FLAG_US_SVG: &[u8] = include_bytes!("../assets/flag-us.svg");
const FLAG_BR_SVG: &[u8] = include_bytes!("../assets/flag-br.svg");
/// Flags are drawn on a 28×18 pixel grid.
const FLAG_ASPECT: f32 = 28.0 / 18.0;
/// Height of the small flag button on the setup screen.
const FLAG_BUTTON_HEIGHT: f32 = 18.0;

/// Bold label and button text size.
pub const LABEL_SIZE: u32 = 13;
/// Body text size.
pub const BODY_SIZE: u32 = 15;
const WORDMARK_ASPECT: f32 = 308.0 / 65.0;

/// Shorten `label` to at most `max_chars` characters by cutting from the
/// start, so the most specific part of a path stays visible.
///
/// ```ignore
/// assert_eq!(elide_start("/home/me/photos/2026", 10), "…otos/2026");
/// ```
pub fn elide_start(label: &str, max_chars: usize) -> String {
    let count = label.chars().count();
    if count <= max_chars {
        return label.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let tail: String = label.chars().skip(count - keep).collect();
    format!("…{tail}")
}

/// Uppercase bold label, e.g. `ORIGIN`.
pub fn caps_label<'a>(content: &str, color: Color) -> Element<'a, Message> {
    text(content.to_uppercase())
        .font(theme::LABEL_FONT)
        .size(LABEL_SIZE)
        .color(color)
        .into()
}

pub fn body<'a>(content: impl text::IntoFragment<'a>, color: Color) -> Element<'a, Message> {
    text(content).size(BODY_SIZE).color(color).into()
}

/// The PIFBIP pixel wordmark at `height` px.
pub fn wordmark<'a>(height: f32) -> Element<'a, Message> {
    svg(svg::Handle::from_memory(WORDMARK_SVG))
        .width(Length::Fixed(height * WORDMARK_ASPECT))
        .height(Length::Fixed(height))
        .into()
}

/// The 8-bit flag of `lang` at `height` px: USA for English, Brazil for
/// Brazilian Portuguese.
pub fn flag<'a>(lang: Lang, height: f32) -> Element<'a, Message> {
    let bytes = match lang {
        Lang::En => FLAG_US_SVG,
        Lang::PtBr => FLAG_BR_SVG,
    };
    svg(svg::Handle::from_memory(bytes))
        .width(Length::Fixed(height * FLAG_ASPECT))
        .height(Length::Fixed(height))
        .into()
}

/// Small flag of the current language; opens the language screen.
pub fn flag_button<'a>(lang: Lang) -> Element<'a, Message> {
    button(flag(lang, FLAG_BUTTON_HEIGHT))
        .padding([4, 6])
        .on_press(Message::ChooseLanguage)
        .style(theme::neutral_button)
        .into()
}

/// 2px horizontal separator.
pub fn hrule<'a>() -> Element<'a, Message> {
    container(
        Space::new()
            .width(Length::Fill)
            .height(Length::Fixed(theme::BORDER_WIDTH)),
    )
    .style(theme::rule)
    .into()
}

fn label_button<'a>(label: &str, on_press: Message) -> button::Button<'a, Message> {
    button(
        text(label.to_uppercase())
            .font(theme::LABEL_FONT)
            .size(LABEL_SIZE),
    )
    .padding([10, 14])
    .on_press(on_press)
}

/// Brand-colored call to action.
pub fn primary_button<'a>(label: &str, on_press: Message) -> Element<'a, Message> {
    label_button(label, on_press)
        .style(theme::primary_button)
        .into()
}

pub fn neutral_button<'a>(label: &str, on_press: Message) -> Element<'a, Message> {
    label_button(label, on_press)
        .style(theme::neutral_button)
        .into()
}

/// `×` at the top right of every screen: quits pifbip (the window may have
/// no decorations, e.g. under a tiling window manager).
pub fn close_button<'a>() -> Element<'a, Message> {
    button(text("×").size(BODY_SIZE + 3).line_height(1.0))
        .padding([2, 9])
        .on_press(Message::Quit)
        .style(theme::neutral_button)
        .into()
}

/// `content` below a bar holding only the close button, top right.
pub fn with_close_bar<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    column![
        row![Space::new().width(Length::Fill), close_button()],
        content
    ]
    .into()
}

/// `[ENTER] move  [CTRL+S] or [→] skip …` — keys in brand color, actions
/// muted. Alternative keys are written `"CTRL+S|→"`; each gets its own
/// brackets, joined by the translated "or".
pub fn key_hints<'a>(hints: &[(&str, &str)], t: &'static Texts) -> Element<'a, Message> {
    let mut line = row![].spacing(18).align_y(Alignment::Center);
    for (keys, action) in hints {
        let mut hint = row![].spacing(6);
        for (position, key) in keys.split('|').enumerate() {
            if position > 0 {
                hint = hint.push(body(t.or, theme::MUTED));
            }
            hint = hint.push(body(format!("[{key}]"), theme::PRIMARY));
        }
        line = line.push(hint.push(body(action.to_string(), theme::MUTED)));
    }
    line.wrap().into()
}

/// The app's single-line text input: `id` for focus, `on_input` per edit,
/// `on_submit` on Enter.
///
/// ```ignore
/// text_field(PROMPT_ID, "type…", &value, Message::Typed, Message::Submit)
/// ```
pub fn text_field<'a>(
    id: Id,
    placeholder: &str,
    value: &str,
    on_input: impl Fn(String) -> Message + 'a,
    on_submit: Message,
) -> Element<'a, Message> {
    text_input(placeholder, value)
        .id(id)
        .on_input(on_input)
        .on_submit(on_submit)
        .size(BODY_SIZE)
        .padding([6, 10])
        .style(theme::input)
        .into()
}

/// `✗ reason` in the alert color.
pub fn error_line<'a>(reason: &str) -> Element<'a, Message> {
    body(format!("✗ {reason}"), theme::PRIMARY)
}

/// A modal box centered over the whole window that swallows clicks behind it.
pub fn modal<'a>(content: Element<'a, Message>, alert: bool) -> Element<'a, Message> {
    let style = if alert {
        theme::alert_panel
    } else {
        theme::panel
    };
    let dialog = container(content).padding(24).max_width(560).style(style);
    opaque(center(dialog).style(|_theme| {
        container::Style {
            background: Some(
                Color {
                    a: 0.75,
                    ..theme::BG
                }
                .into(),
            ),
            ..container::Style::default()
        }
    }))
}

/// "CONNECTING TO nas …" box.
pub fn connecting_modal<'a>(target: &str, t: &'static Texts) -> Element<'a, Message> {
    let content = column![
        caps_label(&(t.connecting_to)(target), theme::TEXT),
        body(t.connecting_detail, theme::MUTED),
    ]
    .spacing(14);
    modal(content.into(), false)
}

/// "✗ SSH ERROR" box with the reason and how to dismiss it.
pub fn error_modal<'a>(reason: &str, t: &'static Texts) -> Element<'a, Message> {
    let content = column![
        caps_label(t.cannot_start, theme::PRIMARY),
        body(reason.to_string(), theme::TEXT),
        body(t.cannot_start_hint, theme::MUTED),
        row![
            Space::new().width(Length::Fill),
            neutral_button(t.dismiss, Message::DismissOverlay)
        ],
    ]
    .spacing(14);
    modal(content.into(), true)
}

#[cfg(test)]
mod tests {
    use super::elide_start;

    #[test]
    fn short_label_is_unchanged() {
        assert_eq!(elide_start("~/Downloads", 20), "~/Downloads");
    }

    #[test]
    fn long_label_keeps_its_tail_within_the_limit() {
        let elided = elide_start("/home/me/photos/2026", 10);
        assert_eq!(elided, "…otos/2026");
        assert_eq!(elided.chars().count(), 10);
    }

    #[test]
    fn multibyte_characters_count_as_one() {
        assert_eq!(elide_start("fotos/ação/🎉", 6), "…ção/🎉");
    }
}
