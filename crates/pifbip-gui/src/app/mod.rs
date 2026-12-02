//! The iced application: Setup → (connecting) → Sorting → Done.

mod done_view;
mod lang_view;
pub mod message;
mod rename;
mod rename_view;
mod setup;
mod setup_view;
mod sorting;
mod sorting_view;

#[cfg(test)]
mod snapshot_tests;

use std::path::PathBuf;

use iced::widget::{operation, stack};
use iced::{Element, Subscription, Task};

use pifbip_core::LocationSpec;

use crate::i18n::{Lang, Texts};

use crate::recent::{self, Recent};
use crate::video::FRAME_INTERVAL;
use crate::widgets::{connecting_modal, error_modal};
use crate::worker::{self, OpenResult};
use message::{KeyPress, Message, SortMsg, key_listener};
use setup::SetupForm;
use sorting::Sorting;

/// Startup values from the command line; `None` falls back to recent.toml.
#[derive(Debug, Clone, Default)]
pub struct Flags {
    pub origin: Option<String>,
    pub destination: Option<String>,
    pub depth: Option<u16>,
    /// Where setup values are remembered; `None` disables persistence.
    pub recent_path: Option<PathBuf>,
}

enum Overlay {
    Connecting(String),
    Error(String),
}

pub struct App {
    /// Interface language; also the one highlighted on the language screen.
    lang: Lang,
    /// The language screen is showing (first at every start).
    choosing_lang: bool,
    setup: SetupForm,
    sorting: Option<Sorting>,
    overlay: Option<Overlay>,
    recent_path: Option<PathBuf>,
}

impl App {
    pub fn new(flags: Flags) -> (Self, Task<Message>) {
        let initial = initial_values(&flags);
        let app = Self {
            lang: initial.lang,
            choosing_lang: true,
            setup: SetupForm::from_recent(initial),
            sorting: None,
            overlay: None,
            recent_path: flags.recent_path,
        };
        (app, Task::none())
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::HighlightLanguage(lang) => {
                self.lang = lang;
                Task::none()
            }
            Message::PickLanguage(lang) => self.pick_language(lang),
            Message::ChooseLanguage => {
                self.choosing_lang = true;
                Task::none()
            }
            Message::Setup(msg) => self.setup.update(msg, self.texts()),
            Message::Start => self.start(),
            Message::Opened(result) => self.opened(result),
            Message::Sort(msg) => self
                .sorting
                .as_mut()
                .map_or_else(Task::none, |s| s.update(msg)),
            Message::Key(key) => self.on_key(key),
            Message::DismissOverlay => {
                self.overlay = None;
                Task::none()
            }
            Message::ToSetup => {
                // Back to the origin/destination screen; dropping the
                // session closes its SSH connections.
                self.sorting = None;
                operation::focus_next()
            }
            Message::Quit => self.quit(),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let keys = iced::event::listen_with(key_listener);
        let plays_video = self.sorting.as_ref().is_some_and(Sorting::plays_video);
        if !plays_video {
            return keys;
        }
        let frames = iced::time::every(FRAME_INTERVAL).map(|_| Message::Sort(SortMsg::VideoTick));
        Subscription::batch([keys, frames])
    }

    pub fn view(&self) -> Element<'_, Message> {
        if self.choosing_lang {
            return lang_view::view(self.lang);
        }
        let t = self.texts();
        let screen = match &self.sorting {
            Some(sorting) if sorting.snapshot.is_done() => done_view::view(&sorting.snapshot, t),
            Some(sorting) => sorting_view::view(sorting, t),
            None => setup_view::view(&self.setup, self.lang),
        };
        match &self.overlay {
            None => screen,
            Some(Overlay::Connecting(target)) => stack![screen, connecting_modal(target, t)].into(),
            Some(Overlay::Error(reason)) => stack![screen, error_modal(reason, t)].into(),
        }
    }

    fn texts(&self) -> &'static Texts {
        self.lang.texts()
    }

    /// Switch to `lang`, remember it, and continue to setup.
    fn pick_language(&mut self, lang: Lang) -> Task<Message> {
        self.lang = lang;
        self.choosing_lang = false;
        self.remember_setup();
        operation::focus_next()
    }

    fn start(&mut self) -> Task<Message> {
        if self.overlay.is_some() || self.sorting.is_some() {
            return Task::none();
        }
        let t = self.texts();
        match self.setup.specs(t) {
            Ok((origin, destination)) => {
                let target = connect_target(&origin, &destination, t);
                self.overlay = Some(Overlay::Connecting(target));
                worker::open_session(origin, destination, self.setup.depth).map(Message::Opened)
            }
            Err(reason) => {
                self.setup.error = Some(reason);
                Task::none()
            }
        }
    }

    fn opened(&mut self, result: OpenResult) -> Task<Message> {
        let (session, snapshot) = match result {
            Ok(opened) => opened,
            Err(reason) => {
                self.overlay = Some(Overlay::Error(reason));
                return Task::none();
            }
        };
        self.overlay = None;
        self.remember_setup();
        let (sorting, task) = Sorting::start(session, snapshot);
        self.sorting = Some(sorting);
        task
    }

    /// Drop the session before exiting so its SSH connection is closed and
    /// its download cache deleted, instead of relying on teardown order. If
    /// pifbip dies before this runs, the next SSH connect sweeps the leftovers.
    fn quit(&mut self) -> Task<Message> {
        self.sorting = None;
        iced::exit()
    }

    fn remember_setup(&self) {
        let Some(path) = &self.recent_path else {
            return;
        };
        // Losing the remembered folders is harmless; never block sorting on it.
        let _ = recent::save(path, &self.setup.to_recent(self.lang));
    }

    fn on_key(&mut self, key: KeyPress) -> Task<Message> {
        if self.choosing_lang {
            return self.on_language_key(key);
        }
        if self.overlay.is_some() {
            return self.on_overlay_key(key);
        }
        match &mut self.sorting {
            Some(sorting) if sorting.snapshot.is_done() => self.on_done_key(key),
            Some(sorting) if key == KeyPress::Escape && sorting.rename.is_none() => {
                self.update(Message::ToSetup)
            }
            Some(sorting) => sorting.on_key(key),
            None if key == KeyPress::Tab => operation::focus_next(),
            None => Task::none(),
        }
    }

    fn on_language_key(&mut self, key: KeyPress) -> Task<Message> {
        match key {
            KeyPress::Left | KeyPress::Right | KeyPress::Tab => {
                self.update(Message::HighlightLanguage(self.lang.next()))
            }
            KeyPress::Enter => self.pick_language(self.lang),
            _ => Task::none(),
        }
    }

    fn on_overlay_key(&mut self, key: KeyPress) -> Task<Message> {
        let dismissable = matches!(self.overlay, Some(Overlay::Error(_)));
        if dismissable && matches!(key, KeyPress::Escape | KeyPress::Enter) {
            self.overlay = None;
        }
        Task::none()
    }

    fn on_done_key(&mut self, key: KeyPress) -> Task<Message> {
        let letter = match key {
            KeyPress::Letter(c) => Some(c.to_ascii_lowercase()),
            _ => None,
        };
        match (key, letter) {
            (KeyPress::CtrlZ | KeyPress::Left, _) | (_, Some('z')) => {
                self.update(Message::Sort(SortMsg::Back))
            }
            (_, Some('n')) => self.update(Message::ToSetup),
            (_, Some('q')) => self.quit(),
            _ => Task::none(),
        }
    }
}

/// Command-line values win over the remembered ones.
fn initial_values(flags: &Flags) -> Recent {
    let remembered = flags
        .recent_path
        .as_deref()
        .map(recent::load)
        .unwrap_or_default();
    Recent {
        origin: flags.origin.clone().unwrap_or(remembered.origin),
        destination: flags.destination.clone().unwrap_or(remembered.destination),
        depth: flags.depth.unwrap_or(remembered.depth),
        lang: remembered.lang,
    }
}

/// What the "CONNECTING TO …" box names: the SSH host(s), else "folders".
fn connect_target(origin: &LocationSpec, destination: &LocationSpec, t: &Texts) -> String {
    let hosts: Vec<&str> = [origin, destination]
        .into_iter()
        .filter_map(|spec| match spec {
            LocationSpec::Ssh { host, .. } => Some(host.as_str()),
            LocationSpec::Local(_) => None,
        })
        .collect();
    if hosts.is_empty() {
        return t.local_folders.into();
    }
    hosts.join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_target_names_ssh_hosts() {
        let local = LocationSpec::parse_local("/tmp");
        let nas = LocationSpec::parse_ssh("nas:/srv").unwrap();
        let t = Lang::En.texts();
        assert_eq!(connect_target(&local, &local, t), "folders");
        assert_eq!(connect_target(&nas, &local, t), "nas");
        assert_eq!(connect_target(&local, &local, Lang::PtBr.texts()), "pastas");
    }

    #[test]
    fn flags_override_remembered_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recent.toml");
        let saved = Recent {
            origin: "/old".into(),
            destination: "/dst".into(),
            depth: 2,
            lang: Lang::PtBr,
        };
        recent::save(&path, &saved).unwrap();
        let flags = Flags {
            origin: Some("/new".into()),
            recent_path: Some(path),
            ..Flags::default()
        };
        let values = initial_values(&flags);
        assert_eq!(
            (
                values.origin.as_str(),
                values.destination.as_str(),
                values.depth
            ),
            ("/new", "/dst", 2)
        );
    }
}
