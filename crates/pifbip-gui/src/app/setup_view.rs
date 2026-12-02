//! Setup screen (scratch 3.1): origin and destination with LOCAL/SSH toggles,
//! scan depth, and START. The flag at the top left reopens the language screen.

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length};

use super::message::{Endpoint, Message, Mode, SetupMsg};
use super::setup::{EndpointField, Probe, SetupForm};
use crate::i18n::{Lang, Texts};
use crate::theme;
use crate::widgets::{
    BODY_SIZE, LABEL_SIZE, body, caps_label, close_button, flag_button, hrule, key_hints,
    neutral_button, primary_button, wordmark,
};

const FORM_WIDTH: f32 = 760.0;

pub fn view(form: &SetupForm, lang: Lang) -> Element<'_, Message> {
    let t = lang.texts();
    let mut content = column![
        header(t),
        hrule(),
        endpoint_block(t.origin, Endpoint::Origin, &form.origin, t),
        endpoint_block(t.destination, Endpoint::Destination, &form.destination, t),
        depth_row(form.depth, t),
    ]
    .spacing(28)
    .max_width(FORM_WIDTH);

    if let Some(error) = &form.error {
        content = content.push(body(format!("✗ {error}"), theme::PRIMARY));
    }
    content = content.push(row![
        Space::new().width(Length::Fill),
        primary_button(t.start, Message::Start)
    ]);
    content = content.push(key_hints(
        &[
            ("TAB", t.hint_next_field),
            ("ENTER", t.hint_start),
            ("host:/path", t.hint_over_ssh),
        ],
        t,
    ));

    let top_bar = row![
        flag_button(lang),
        Space::new().width(Length::Fill),
        close_button()
    ];
    let centered = container(content)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(32);
    container(column![top_bar, centered])
        .padding(14)
        .style(theme::root)
        .into()
}

/// Wordmark with the tagline and version underneath.
fn header<'a>(t: &'static Texts) -> Element<'a, Message> {
    let version = concat!("v", env!("CARGO_PKG_VERSION"));
    column![
        wordmark(44.0),
        row![body(t.tagline, theme::PRIMARY), body(version, theme::MUTED)].spacing(16)
    ]
    .spacing(10)
    .into()
}

fn endpoint_block<'a>(
    label: &str,
    endpoint: Endpoint,
    field: &'a EndpointField,
    t: &'static Texts,
) -> Element<'a, Message> {
    let title = row![
        caps_label(label, theme::TEXT),
        Space::new().width(Length::Fill),
        mode_toggle(endpoint, field.mode),
    ]
    .align_y(Alignment::Center);

    column![title, input_row(endpoint, field, t), probe_line(field, t)]
        .spacing(10)
        .into()
}

fn mode_toggle<'a>(endpoint: Endpoint, current: Mode) -> Element<'a, Message> {
    let side = |label: &str, mode: Mode| {
        button(
            text(label.to_string())
                .font(theme::LABEL_FONT)
                .size(LABEL_SIZE - 1),
        )
        .padding([6, 10])
        .on_press(Message::Setup(SetupMsg::SetMode(endpoint, mode)))
        .style(theme::toggle(current == mode))
    };
    row![side("LOCAL", Mode::Local), side("SSH", Mode::Ssh)].into()
}

fn input_row<'a>(
    endpoint: Endpoint,
    field: &'a EndpointField,
    t: &'static Texts,
) -> Element<'a, Message> {
    let placeholder = match field.mode {
        Mode::Local => "~/Downloads",
        Mode::Ssh => t.placeholder_ssh,
    };
    let input = text_input(placeholder, &field.input)
        .on_input(move |value| Message::Setup(SetupMsg::Input(endpoint, value)))
        .on_submit(Message::Start)
        .size(BODY_SIZE)
        .padding([8, 12])
        .style(theme::input);

    let test = neutral_button(t.test, Message::Setup(SetupMsg::Test(endpoint)));
    let mut line = row![input].spacing(10).align_y(Alignment::Center);
    if field.mode == Mode::Local {
        line = line.push(neutral_button(
            t.browse,
            Message::Setup(SetupMsg::Browse(endpoint)),
        ));
    }
    line.push(test).into()
}

fn probe_line<'a>(field: &'a EndpointField, t: &'static Texts) -> Element<'a, Message> {
    let hint = match field.mode {
        Mode::Local => t.field_hint_local,
        Mode::Ssh => t.field_hint_ssh,
    };
    match &field.probe {
        Probe::Idle => body(hint, theme::MUTED),
        Probe::Checking => body(t.probing, theme::PRIMARY),
        Probe::Ready { files, folders } => body(
            format!("✓ {}", (t.probe_summary)(*files, *folders)),
            theme::OK,
        ),
        Probe::Failed(reason) => body(format!("✗ {reason}"), theme::PRIMARY),
    }
}

fn depth_row<'a>(depth: u16, t: &'static Texts) -> Element<'a, Message> {
    row![
        caps_label(t.depth, theme::TEXT),
        neutral_button("-", Message::Setup(SetupMsg::DepthDown)),
        body(depth.to_string(), theme::PRIMARY),
        neutral_button("+", Message::Setup(SetupMsg::DepthUp)),
        body(t.depth_hint, theme::MUTED),
    ]
    .spacing(14)
    .align_y(Alignment::Center)
    .into()
}
