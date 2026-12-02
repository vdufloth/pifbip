//! Setup screen state: origin and destination, each LOCAL or SSH, plus depth.

use iced::Task;

use pifbip_core::LocationSpec;

use super::message::{Endpoint, Message, Mode, SetupMsg};
use crate::i18n::Texts;
use crate::recent::Recent;
use crate::worker;

const MAX_DEPTH: u16 = 9;

/// Result of the TEST button for one endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    Idle,
    Checking,
    Ready { files: usize, folders: usize },
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct EndpointField {
    pub mode: Mode,
    pub input: String,
    pub probe: Probe,
}

impl EndpointField {
    /// Pre-fill from text, picking SSH mode when it looks like `host:/path`.
    pub fn from_input(input: String) -> Self {
        let mode = detect_mode(&input).unwrap_or(Mode::Local);
        Self {
            mode,
            input,
            probe: Probe::Idle,
        }
    }

    /// Parse according to the selected mode.
    pub fn spec(&self, t: &Texts) -> Result<LocationSpec, String> {
        match self.mode {
            Mode::Local if self.input.trim().is_empty() => Err(t.choose_folder.into()),
            Mode::Local => Ok(LocationSpec::parse_local(&self.input)),
            Mode::Ssh => LocationSpec::parse_ssh(&self.input).map_err(|e| e.to_string()),
        }
    }

    fn set_input(&mut self, input: String) {
        // Typing `host:/path` in LOCAL mode flips to SSH automatically.
        if let Some(Mode::Ssh) = detect_mode(&input) {
            self.mode = Mode::Ssh;
        }
        self.input = input;
        self.probe = Probe::Idle;
    }
}

fn detect_mode(input: &str) -> Option<Mode> {
    match LocationSpec::parse(input).ok()? {
        LocationSpec::Ssh { .. } => Some(Mode::Ssh),
        LocationSpec::Local(_) => Some(Mode::Local),
    }
}

#[derive(Debug, Clone)]
pub struct SetupForm {
    pub origin: EndpointField,
    pub destination: EndpointField,
    pub depth: u16,
    pub error: Option<String>,
}

impl SetupForm {
    pub fn from_recent(recent: Recent) -> Self {
        Self {
            origin: EndpointField::from_input(recent.origin),
            destination: EndpointField::from_input(recent.destination),
            depth: recent.depth.min(MAX_DEPTH),
            error: None,
        }
    }

    /// The values to remember; the language is the app's, not the form's.
    pub fn to_recent(&self, lang: crate::i18n::Lang) -> Recent {
        Recent {
            origin: self.origin.input.clone(),
            destination: self.destination.input.clone(),
            depth: self.depth,
            lang,
        }
    }

    fn field_mut(&mut self, endpoint: Endpoint) -> &mut EndpointField {
        match endpoint {
            Endpoint::Origin => &mut self.origin,
            Endpoint::Destination => &mut self.destination,
        }
    }

    /// Both specs, or a message naming the field that is wrong.
    pub fn specs(&self, t: &Texts) -> Result<(LocationSpec, LocationSpec), String> {
        let origin = self
            .origin
            .spec(t)
            .map_err(|e| format!("{}: {e}", t.origin))?;
        let destination = self
            .destination
            .spec(t)
            .map_err(|e| format!("{}: {e}", t.destination))?;
        Ok((origin, destination))
    }

    pub fn update(&mut self, message: SetupMsg, t: &Texts) -> Task<Message> {
        self.error = None;
        match message {
            SetupMsg::Input(endpoint, text) => self.field_mut(endpoint).set_input(text),
            SetupMsg::SetMode(endpoint, mode) => {
                let field = self.field_mut(endpoint);
                field.mode = mode;
                field.probe = Probe::Idle;
            }
            SetupMsg::Browse(endpoint) => self.browse(endpoint),
            SetupMsg::Test(endpoint) => return self.test(endpoint, t),
            SetupMsg::Tested(endpoint, result) => {
                self.field_mut(endpoint).probe = match result {
                    Ok((files, folders)) => Probe::Ready { files, folders },
                    Err(reason) => Probe::Failed(reason),
                };
            }
            SetupMsg::DepthDown => self.depth = self.depth.saturating_sub(1),
            SetupMsg::DepthUp => self.depth = (self.depth + 1).min(MAX_DEPTH),
        }
        Task::none()
    }

    fn browse(&mut self, endpoint: Endpoint) {
        // The native picker only knows the local disk.
        let Some(folder) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        let field = self.field_mut(endpoint);
        field.mode = Mode::Local;
        field.set_input(folder.display().to_string());
    }

    fn test(&mut self, endpoint: Endpoint, t: &Texts) -> Task<Message> {
        let depth = self.depth;
        let field = self.field_mut(endpoint);
        let spec = match field.spec(t) {
            Ok(spec) => spec,
            Err(reason) => {
                field.probe = Probe::Failed(reason);
                return Task::none();
            }
        };
        field.probe = Probe::Checking;
        worker::probe(spec, depth)
            .map(move |result| Message::Setup(SetupMsg::Tested(endpoint, result)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;

    #[test]
    fn scp_style_input_prefills_ssh_mode() {
        assert_eq!(EndpointField::from_input("nas:/srv".into()).mode, Mode::Ssh);
        assert_eq!(EndpointField::from_input("~/in".into()).mode, Mode::Local);
    }

    #[test]
    fn typing_remote_path_switches_to_ssh() {
        let mut field = EndpointField::from_input(String::new());
        field.set_input("me@box:photos".into());
        assert_eq!(field.mode, Mode::Ssh);
    }

    #[test]
    fn ssh_mode_rejects_plain_paths() {
        let mut field = EndpointField::from_input("/tmp".into());
        field.mode = Mode::Ssh;
        assert!(
            field
                .spec(Lang::En.texts())
                .unwrap_err()
                .contains("not an SSH location")
        );
    }

    #[test]
    fn specs_names_the_failing_field() {
        let form = SetupForm::from_recent(Recent {
            origin: "/tmp".into(),
            destination: String::new(),
            depth: 0,
            lang: Lang::En,
        });
        assert_eq!(
            form.specs(Lang::En.texts()).unwrap_err(),
            "destination: choose a folder"
        );
        assert_eq!(
            form.specs(Lang::PtBr.texts()).unwrap_err(),
            "destino: escolha uma pasta"
        );
    }

    #[test]
    fn depth_is_clamped() {
        let mut form = SetupForm::from_recent(Recent::default());
        let _ = form.update(SetupMsg::DepthDown, Lang::En.texts());
        assert_eq!(form.depth, 0);
        for _ in 0..20 {
            let _ = form.update(SetupMsg::DepthUp, Lang::En.texts());
        }
        assert_eq!(form.depth, MAX_DEPTH);
    }
}
