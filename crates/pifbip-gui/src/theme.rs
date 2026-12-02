//! "Deep dark 8-bit" theme: near-black terminal surfaces, square 2px borders,
//! hard pixel shadows, and the pifbip brand orange-red `#FF3C00` as the only
//! accent. Every widget style the app uses lives here, so the look can be
//! changed in one place.

use iced::widget::{button, container, progress_bar, text_input};
use iced::{Background, Border, Color, Font, Pixels, Settings, Shadow, Theme, Vector, font};

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

pub const BG: Color = rgb(0x0B, 0x0B, 0x0C);
/// Panel background, also as raw RGB for ffmpeg's video padding.
pub const SURFACE_RGB: [u8; 3] = [0x14, 0x14, 0x16];
pub const SURFACE: Color = rgb(SURFACE_RGB[0], SURFACE_RGB[1], SURFACE_RGB[2]);
pub const RAISED: Color = rgb(0x1C, 0x1C, 0x1F);
pub const BORDER: Color = rgb(0x2A, 0x2A, 0x2E);
pub const TEXT: Color = rgb(0xC9, 0xC9, 0xC9);
pub const MUTED: Color = rgb(0x6E, 0x6E, 0x73);
/// Brand primary — orange-red.
pub const PRIMARY: Color = rgb(0xFF, 0x3C, 0x00);
pub const PRIMARY_DIM: Color = rgb(0x4A, 0x14, 0x00);
pub const OK: Color = rgb(0x3F, 0xB9, 0x50);

const FONT_FAMILY: &str = "JetBrains Mono";
/// Uppercase labels, headings and button text (JetBrains Mono Bold, OFL).
/// The pixel look is kept only in the wordmark SVG; text stays readable.
pub const LABEL_FONT: Font = Font {
    weight: font::Weight::Bold,
    ..Font::with_name(FONT_FAMILY)
};
/// Body, lists and text previews (JetBrains Mono Regular, OFL).
pub const BODY_FONT: Font = Font::with_name(FONT_FAMILY);

pub const BORDER_WIDTH: f32 = 2.0;
const BODY_TEXT_SIZE: f32 = 15.0;
const BODY_FONT_BYTES: &[u8] = include_bytes!("../assets/JetBrainsMono-Regular.ttf");
const LABEL_FONT_BYTES: &[u8] = include_bytes!("../assets/JetBrainsMono-Bold.ttf");
/// Offset of the hard "pixel" drop shadow under primary buttons.
const PIXEL_SHADOW: Vector = Vector::new(3.0, 3.0);

/// Embedded fonts and default text settings, shared by the app and the
/// headless snapshot tests so both render identically.
pub fn settings() -> Settings {
    Settings {
        fonts: vec![BODY_FONT_BYTES.into(), LABEL_FONT_BYTES.into()],
        default_font: BODY_FONT,
        default_text_size: Pixels(BODY_TEXT_SIZE),
        ..Settings::default()
    }
}

pub fn theme() -> Theme {
    Theme::custom(
        "pifbip-deep-dark",
        iced::theme::Palette {
            background: BG,
            text: TEXT,
            primary: PRIMARY,
            success: OK,
            warning: PRIMARY,
            danger: PRIMARY,
        },
    )
}

/// Square border; radius stays 0 everywhere for the 8-bit look.
fn square(color: Color) -> Border {
    Border {
        color,
        width: BORDER_WIDTH,
        radius: 0.0.into(),
    }
}

fn filled(background: Color, text: Color, border: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(background)),
        text_color: Some(text),
        border: square(border),
        ..container::Style::default()
    }
}

// --- containers ------------------------------------------------------------

/// Borderless fill of one color.
fn flat(background: Color) -> container::Style {
    container::Style {
        border: Border::default(),
        ..filled(background, TEXT, background)
    }
}

pub fn root(_theme: &Theme) -> container::Style {
    flat(BG)
}

pub fn panel(_theme: &Theme) -> container::Style {
    filled(SURFACE, TEXT, BORDER)
}

/// Error/attention overlay box.
pub fn alert_panel(_theme: &Theme) -> container::Style {
    filled(SURFACE, TEXT, PRIMARY)
}

/// Current row in the file list: dim brand fill with a bright bar look.
pub fn current_row(_theme: &Theme) -> container::Style {
    flat(PRIMARY_DIM)
}

/// Thin separator line.
pub fn rule(_theme: &Theme) -> container::Style {
    flat(BORDER)
}

// --- buttons ---------------------------------------------------------------

fn pixel_button(background: Color, text: Color, border: Color, shadow: bool) -> button::Style {
    button::Style {
        background: Some(Background::Color(background)),
        text_color: text,
        border: square(border),
        shadow: if shadow {
            Shadow {
                color: PRIMARY_DIM,
                offset: PIXEL_SHADOW,
                blur_radius: 0.0,
            }
        } else {
            Shadow::default()
        },
        snap: true,
    }
}

/// Call to action: brand fill + pixel shadow; "pressed" drops the shadow so
/// the button looks pushed in.
pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Pressed => pixel_button(PRIMARY, BG, PRIMARY, false),
        _ => pixel_button(PRIMARY, BG, PRIMARY, true),
    }
}

pub fn neutral_button(_theme: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Hovered => pixel_button(RAISED, TEXT, PRIMARY, false),
        _ => pixel_button(RAISED, TEXT, BORDER, false),
    }
}

/// LOCAL / SSH segmented toggle: the active side is filled with the brand.
pub fn toggle(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| match (active, status) {
        (true, _) => pixel_button(PRIMARY, BG, PRIMARY, false),
        (false, button::Status::Hovered) => pixel_button(RAISED, TEXT, PRIMARY, false),
        (false, _) => pixel_button(SURFACE, MUTED, BORDER, false),
    }
}

/// Language card: brand border and pixel shadow when highlighted.
pub fn card(highlighted: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| match (highlighted, status) {
        (true, _) => pixel_button(SURFACE, TEXT, PRIMARY, true),
        (false, button::Status::Hovered) => pixel_button(SURFACE, TEXT, MUTED, false),
        (false, _) => pixel_button(SURFACE, TEXT, BORDER, false),
    }
}

/// Suggestion row: dim brand when selected, flat otherwise.
pub fn suggestion(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let background = match (selected, status) {
            (true, _) => PRIMARY_DIM,
            (false, button::Status::Hovered) => RAISED,
            (false, _) => SURFACE,
        };
        let edge = if selected { PRIMARY } else { background };
        button::Style {
            border: Border {
                width: 0.0,
                ..square(edge)
            },
            ..pixel_button(background, TEXT, edge, false)
        }
    }
}

// --- inputs ----------------------------------------------------------------

pub fn input(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let edge = match status {
        text_input::Status::Focused { .. } => PRIMARY,
        text_input::Status::Hovered => MUTED,
        _ => BORDER,
    };
    text_input::Style {
        background: Background::Color(RAISED),
        border: square(edge),
        icon: MUTED,
        placeholder: MUTED,
        value: TEXT,
        selection: PRIMARY_DIM,
    }
}

pub fn progress(_theme: &Theme) -> progress_bar::Style {
    progress_bar::Style {
        background: Background::Color(PRIMARY_DIM),
        bar: Background::Color(PRIMARY),
        border: Border::default(),
    }
}
