//! Every message the app handles, grouped per screen.

use iced::event::Status;
use iced::keyboard::{self, Key, key::Named};
use iced::window;

use crate::preview::PreviewResult;
use crate::worker::{OpResult, OpenResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endpoint {
    Origin,
    Destination,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Local,
    Ssh,
}

#[derive(Debug, Clone)]
pub enum SetupMsg {
    Input(Endpoint, String),
    SetMode(Endpoint, Mode),
    Browse(Endpoint),
    Test(Endpoint),
    Tested(Endpoint, Result<String, String>),
    DepthDown,
    DepthUp,
}

#[derive(Debug, Clone)]
pub enum SortMsg {
    InputChanged(String),
    /// Enter: move to the typed folder (empty input = skip).
    Submit,
    Back,
    Pick(usize),
    OpDone(OpResult),
    PreviewLoaded(PreviewResult),
    /// The file list scrolled: offset from the top and visible height, px.
    ListScrolled {
        offset: f32,
        height: f32,
    },
    VideoTick,
}

/// Keys the app reacts to globally (outside of text editing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPress {
    Up,
    Down,
    Tab,
    Left,
    Right,
    Escape,
    Enter,
    CtrlS,
    CtrlZ,
    /// A plain letter no widget consumed (Done-screen shortcuts).
    Letter(char),
}

#[derive(Debug, Clone)]
pub enum Message {
    Setup(SetupMsg),
    Start,
    Opened(OpenResult),
    Sort(SortMsg),
    Key(KeyPress),
    DismissOverlay,
    NewSession,
    Quit,
}

/// Map raw keyboard events to [`KeyPress`]. A plain function (no captures)
/// because `event::listen_with` takes a fn pointer.
pub fn key_listener(event: iced::Event, status: Status, _window: window::Id) -> Option<Message> {
    let iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event else {
        return None;
    };
    let press = match (key.as_ref(), modifiers.command()) {
        (Key::Character("s"), true) => KeyPress::CtrlS,
        (Key::Character("z"), true) => KeyPress::CtrlZ,
        (Key::Named(named), _) => named_key(named)?,
        // Letters typed into an input are captured; only free ones count.
        (Key::Character(c), false) if status == Status::Ignored => {
            KeyPress::Letter(c.chars().next()?.to_ascii_lowercase())
        }
        _ => return None,
    };
    Some(Message::Key(press))
}

fn named_key(named: Named) -> Option<KeyPress> {
    match named {
        Named::ArrowUp => Some(KeyPress::Up),
        Named::ArrowDown => Some(KeyPress::Down),
        Named::Tab => Some(KeyPress::Tab),
        Named::ArrowLeft => Some(KeyPress::Left),
        Named::ArrowRight => Some(KeyPress::Right),
        Named::Escape => Some(KeyPress::Escape),
        Named::Enter => Some(KeyPress::Enter),
        _ => None,
    }
}
