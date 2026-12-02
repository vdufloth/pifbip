//! Setup screen (scratch 3.1): origin and destination with LOCAL/SSH toggles,
//! scan depth, and START.

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length};

use super::message::{Endpoint, Message, Mode, SetupMsg};
use super::setup::{EndpointField, Probe, SetupForm};
use crate::theme;
use crate::widgets::{
    BODY_SIZE, LABEL_SIZE, body, caps_label, hrule, key_hints, neutral_button, primary_button,
    with_close_bar, wordmark,
};

const FORM_WIDTH: f32 = 760.0;

pub fn view(form: &SetupForm) -> Element<'_, Message> {
    let mut content = column![
        header(),
        hrule(),
        endpoint_block("origin", Endpoint::Origin, &form.origin),
        endpoint_block("destination", Endpoint::Destination, &form.destination),
        depth_row(form.depth),
    ]
    .spacing(28)
    .max_width(FORM_WIDTH);

    if let Some(error) = &form.error {
        content = content.push(body(format!("✗ {error}"), theme::PRIMARY));
    }
    content = content.push(row![
        Space::new().width(Length::Fill),
        primary_button("▶ start  [enter]", Message::Start)
    ]);
    content = content.push(key_hints(&[
        ("TAB", "next field"),
        ("ENTER", "start"),
        ("host:/path", "sorts over ssh"),
    ]));

    let centered = container(content)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(32);
    container(with_close_bar(centered.into()))
        .padding(14)
        .style(theme::root)
        .into()
}

/// Wordmark with the tagline underneath in the brand color.
fn header<'a>() -> Element<'a, Message> {
    column![
        wordmark(44.0),
        body("put in folder by interactive prompt", theme::PRIMARY),
    ]
    .spacing(10)
    .into()
}

fn endpoint_block<'a>(
    label: &str,
    endpoint: Endpoint,
    field: &'a EndpointField,
) -> Element<'a, Message> {
    let title = row![
        caps_label(label, theme::TEXT),
        Space::new().width(Length::Fill),
        mode_toggle(endpoint, field.mode),
    ]
    .align_y(Alignment::Center);

    column![title, input_row(endpoint, field), probe_line(field)]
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

fn input_row<'a>(endpoint: Endpoint, field: &'a EndpointField) -> Element<'a, Message> {
    let placeholder = match field.mode {
        Mode::Local => "~/Downloads",
        Mode::Ssh => "host:/path  or  user@host:/path",
    };
    let input = text_input(placeholder, &field.input)
        .on_input(move |value| Message::Setup(SetupMsg::Input(endpoint, value)))
        .on_submit(Message::Start)
        .size(BODY_SIZE)
        .padding([8, 12])
        .style(theme::input);

    let test = neutral_button("test", Message::Setup(SetupMsg::Test(endpoint)));
    let mut line = row![input].spacing(10).align_y(Alignment::Center);
    if field.mode == Mode::Local {
        line = line.push(neutral_button(
            "browse",
            Message::Setup(SetupMsg::Browse(endpoint)),
        ));
    }
    line.push(test).into()
}

fn probe_line(field: &EndpointField) -> Element<'_, Message> {
    let hint = match field.mode {
        Mode::Local => "a folder on this computer",
        Mode::Ssh => "uses your ssh config, agent and keys (no password prompts)",
    };
    match &field.probe {
        Probe::Idle => body(hint, theme::MUTED),
        Probe::Checking => body("● connecting…", theme::PRIMARY),
        Probe::Ready(summary) => body(format!("✓ {summary}"), theme::OK),
        Probe::Failed(reason) => body(format!("✗ {reason}"), theme::PRIMARY),
    }
}

fn depth_row<'a>(depth: u16) -> Element<'a, Message> {
    row![
        caps_label("depth", theme::TEXT),
        neutral_button("-", Message::Setup(SetupMsg::DepthDown)),
        body(depth.to_string(), theme::PRIMARY),
        neutral_button("+", Message::Setup(SetupMsg::DepthUp)),
        body("subfolder levels scanned in origin", theme::MUTED),
    ]
    .spacing(14)
    .align_y(Alignment::Center)
    .into()
}
