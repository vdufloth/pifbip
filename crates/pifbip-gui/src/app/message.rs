//! Every message the app handles, grouped per screen.

use iced::event::Status;
use iced::keyboard::{self, Key, key::Named};
use iced::window;

use crate::i18n::Lang;
use crate::preview::PreviewResult;
use crate::worker::{OpResult, OpenResult, RenameResult};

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
    /// TEST result: (files, folders) found, or why it failed.
    Tested(Endpoint, Result<(usize, usize), String>),
    DepthDown,
    DepthUp,
}

#[derive(Debug, Clone)]
pub enum SortMsg {
    InputChanged(String),
    /// Enter: move to the selected folder (or the offered new one).
    Submit,
    Back,
    Pick(usize),
    OpDone(OpResult),
    /// Preview of file `index`, which may no longer be the current one.
    PreviewLoaded(usize, PreviewResult),
    /// The file list scrolled: offset from the top and visible height, px.
    ListScrolled {
        offset: f32,
        height: f32,
    },
    VideoTick,
    RenameInput(String),
    /// Enter in the rename dialog.
    SubmitRename,
    /// The rename finished: the fresh snapshot, or why it failed.
    Renamed(RenameResult),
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
    CtrlN,
    CtrlZ,
    CtrlR,
    /// A printable character no widget consumed, as typed (case kept):
    /// Done-screen shortcuts, or text for the MOVE TO prompt when it lost
    /// focus.
    Letter(char),
}

#[derive(Debug, Clone)]
pub enum Message {
    /// Highlight a language on the language screen (←/→).
    HighlightLanguage(Lang),
    /// Use this language and continue to setup (Enter or a click).
    PickLanguage(Lang),
    /// Reopen the language screen from setup.
    ChooseLanguage,
    Setup(SetupMsg),
    Start,
    Opened(OpenResult),
    Sort(SortMsg),
    Key(KeyPress),
    DismissOverlay,
    /// Leave sorting (or Done) for the origin/destination setup screen.
    ToSetup,
    Quit,
}

/// Map raw keyboard events to [`KeyPress`]. A plain function (no captures)
/// because `event::listen_with` takes a fn pointer.
pub fn key_listener(event: iced::Event, status: Status, _window: window::Id) -> Option<Message> {
    let iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        modifiers,
        text,
        ..
    }) = event
    else {
        return None;
    };
    let press = match (key.as_ref(), modifiers.command()) {
        // A free Space is text too: on an empty prompt it means skip.
        (Key::Named(Named::Space), false) if status == Status::Ignored => KeyPress::Letter(' '),
        (Key::Character("n"), true) => KeyPress::CtrlN,
        (Key::Character("z"), true) => KeyPress::CtrlZ,
        (Key::Character("r"), true) => KeyPress::CtrlR,
        (Key::Named(named), _) => named_key(named)?,
        // Characters typed into an input are captured; only free ones count.
        (Key::Character(_), false) if status == Status::Ignored => {
            KeyPress::Letter(text?.chars().next()?)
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
