//! User-facing text in every supported language.
//!
//! Each language is one [`Texts`] table, so a missing translation is a compile
//! error rather than a blank label. Views take `&Texts` and never hold literal
//! strings. Technical details from ssh, the filesystem or the core engine are
//! shown as they come (usually English).

use serde::{Deserialize, Serialize};

/// A supported interface language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    #[serde(rename = "en")]
    En,
    #[serde(rename = "pt-BR")]
    PtBr,
}

impl Lang {
    /// Every language, in the order the language screen shows them.
    pub const ALL: [Lang; 2] = [Lang::En, Lang::PtBr];

    /// The text table for this language.
    ///
    /// ```ignore
    /// assert_eq!(Lang::PtBr.texts().origin, "origem");
    /// ```
    pub fn texts(self) -> &'static Texts {
        match self {
            Lang::En => &EN,
            Lang::PtBr => &PT_BR,
        }
    }

    /// The other language: the language screen has exactly two choices.
    pub fn next(self) -> Lang {
        match self {
            Lang::En => Lang::PtBr,
            Lang::PtBr => Lang::En,
        }
    }
}

/// Every string the GUI shows. Formatted strings are plain function pointers
/// so each language can order the words its own way.
pub struct Texts {
    // language screen
    pub language_name: &'static str,
    pub choose_language: &'static str,
    pub hint_switch: &'static str,
    pub hint_confirm: &'static str,
    // setup screen
    pub tagline: &'static str,
    pub origin: &'static str,
    pub destination: &'static str,
    pub browse: &'static str,
    pub test: &'static str,
    pub start: &'static str,
    pub depth: &'static str,
    pub depth_hint: &'static str,
    pub placeholder_ssh: &'static str,
    pub field_hint_local: &'static str,
    pub field_hint_ssh: &'static str,
    pub probing: &'static str,
    pub probe_summary: fn(usize, usize) -> String,
    pub choose_folder: &'static str,
    pub hint_next_field: &'static str,
    pub hint_start: &'static str,
    pub hint_over_ssh: &'static str,
    // connecting / error boxes
    pub connecting_to: fn(&str) -> String,
    pub connecting_detail: &'static str,
    pub local_folders: &'static str,
    pub cannot_start: &'static str,
    pub cannot_start_hint: &'static str,
    pub dismiss: &'static str,
    // sorting screen
    pub return_to_setup_button: &'static str,
    pub counts: fn(usize, usize) -> String,
    pub files: &'static str,
    pub tag_moved: &'static str,
    pub tag_skipped: &'static str,
    pub loading_preview: &'static str,
    pub starting_video: &'static str,
    pub no_preview: &'static str,
    pub move_to: &'static str,
    pub prompt_placeholder: &'static str,
    pub more_matches: fn(usize) -> String,
    pub no_matching_folder: &'static str,
    pub new_folder_unnamed: &'static str,
    pub folder_exists: fn(&str) -> String,
    pub or: &'static str,
    pub hint_move: &'static str,
    pub hint_new_folder: &'static str,
    pub hint_complete: &'static str,
    pub hint_select: &'static str,
    pub hint_skip: &'static str,
    pub hint_back: &'static str,
    pub hint_return_to_setup: &'static str,
    pub working: &'static str,
    pub moved_to: fn(&str, &str) -> String,
    pub skipped: &'static str,
    pub undone: &'static str,
    pub at_start: &'static str,
    pub hint_rename: &'static str,
    pub nothing_to_rename: &'static str,
    pub renamed: fn(&str, &str) -> String,
    // rename dialog
    pub rename_title: &'static str,
    pub rename_current: &'static str,
    pub rename_new: &'static str,
    pub hint_confirm_rename: &'static str,
    pub hint_cancel: &'static str,
    // done screen
    pub all_sorted: &'static str,
    pub stat_moved: &'static str,
    pub stat_skipped: &'static str,
    pub stat_total: &'static str,
    pub done_back: &'static str,
    pub new_session: &'static str,
    pub quit: &'static str,
}

static EN: Texts = Texts {
    language_name: "English",
    choose_language: "choose your language",
    hint_switch: "switch",
    hint_confirm: "confirm",
    tagline: "put in folder by interactive prompt",
    origin: "origin",
    destination: "destination",
    browse: "browse",
    test: "test",
    start: "▶ start  [enter]",
    depth: "depth",
    depth_hint: "subfolder levels scanned in origin",
    placeholder_ssh: "host:/path  or  user@host:/path",
    field_hint_local: "a folder on this computer",
    field_hint_ssh: "uses your ssh config, agent and keys (no password prompts)",
    probing: "● connecting…",
    probe_summary: |files, folders| format!("{files} files · {folders} folders"),
    choose_folder: "choose a folder",
    hint_next_field: "next field",
    hint_start: "start",
    hint_over_ssh: "sorts over ssh",
    connecting_to: |target| format!("connecting to {target} …"),
    connecting_detail: "ssh handshake, then scanning folders",
    local_folders: "folders",
    cannot_start: "✗ cannot start",
    cannot_start_hint: "check the path, ssh-agent and ~/.ssh/config",
    dismiss: "[enter] back",
    return_to_setup_button: "◀ return [esc]",
    counts: |moved, skipped| format!("moved {moved} · skipped {skipped}"),
    files: "files",
    tag_moved: "moved",
    tag_skipped: "skipped",
    loading_preview: "⇣ loading preview…",
    starting_video: "starting video…",
    no_preview: "no preview",
    move_to: "move to ▶",
    prompt_placeholder: "type to filter folders, or a new folder name",
    more_matches: |hidden| format!("  … {hidden} more, keep typing"),
    no_matching_folder: "no folder matches; press ctrl+n to create it",
    new_folder_unnamed: "type a name for the new folder first",
    folder_exists: |name| format!("'{name}' already exists; press enter to move there"),
    or: "or",
    hint_move: "move to selected",
    hint_new_folder: "move to new folder",
    hint_complete: "complete",
    hint_select: "select",
    hint_skip: "skip",
    hint_back: "back",
    hint_return_to_setup: "return to setup",
    working: "working…",
    moved_to: |folder, name| format!("moved ▶ {folder}/{name}"),
    skipped: "skipped",
    undone: "undone",
    at_start: "already at the first file",
    hint_rename: "rename folder",
    nothing_to_rename: "select an existing folder to rename",
    renamed: |old, new| format!("renamed ▶ {old} → {new}"),
    rename_title: "rename folder",
    rename_current: "current name",
    rename_new: "new name",
    hint_confirm_rename: "rename",
    hint_cancel: "cancel",
    all_sorted: "▓▓ all sorted ▓▓",
    stat_moved: "moved",
    stat_skipped: "skipped",
    stat_total: "total",
    done_back: "◀ back [z]",
    new_session: "new session [n]",
    quit: "quit [q]",
};

static PT_BR: Texts = Texts {
    language_name: "Português (Brasil)",
    choose_language: "escolha seu idioma",
    hint_switch: "alternar",
    hint_confirm: "confirmar",
    tagline: "coloque em pastas por prompt interativo",
    origin: "origem",
    destination: "destino",
    browse: "procurar",
    test: "testar",
    start: "▶ iniciar  [enter]",
    depth: "profundidade",
    depth_hint: "níveis de subpastas lidos na origem",
    placeholder_ssh: "host:/caminho  ou  usuario@host:/caminho",
    field_hint_local: "uma pasta neste computador",
    field_hint_ssh: "usa sua config ssh, agente e chaves (sem pedir senha)",
    probing: "● conectando…",
    probe_summary: |files, folders| format!("{files} arquivos · {folders} pastas"),
    choose_folder: "escolha uma pasta",
    hint_next_field: "próximo campo",
    hint_start: "iniciar",
    hint_over_ssh: "organiza via ssh",
    connecting_to: |target| format!("conectando a {target} …"),
    connecting_detail: "handshake ssh, depois leitura das pastas",
    local_folders: "pastas",
    cannot_start: "✗ não foi possível iniciar",
    cannot_start_hint: "verifique o caminho, o ssh-agent e o ~/.ssh/config",
    dismiss: "[enter] voltar",
    return_to_setup_button: "◀ voltar [esc]",
    counts: |moved, skipped| format!("movidos {moved} · pulados {skipped}"),
    files: "arquivos",
    tag_moved: "movido",
    tag_skipped: "pulado",
    loading_preview: "⇣ carregando prévia…",
    starting_video: "iniciando vídeo…",
    no_preview: "sem prévia",
    move_to: "mover para ▶",
    prompt_placeholder: "digite para filtrar pastas ou o nome de uma nova",
    more_matches: |hidden| format!("  … mais {hidden}, continue digitando"),
    no_matching_folder: "nenhuma pasta corresponde; pressione ctrl+n para criá-la",
    new_folder_unnamed: "digite um nome para a nova pasta primeiro",
    folder_exists: |name| format!("'{name}' já existe; pressione enter para mover para ela"),
    or: "ou",
    hint_move: "mover para a selecionada",
    hint_new_folder: "mover para nova pasta",
    hint_complete: "completar",
    hint_select: "selecionar",
    hint_skip: "pular",
    hint_back: "voltar",
    hint_return_to_setup: "voltar à configuração",
    working: "processando…",
    moved_to: |folder, name| format!("movido ▶ {folder}/{name}"),
    skipped: "pulado",
    undone: "desfeito",
    at_start: "já está no primeiro arquivo",
    hint_rename: "renomear pasta",
    nothing_to_rename: "selecione uma pasta existente para renomear",
    renamed: |old, new| format!("renomeada ▶ {old} → {new}"),
    rename_title: "renomear pasta",
    rename_current: "nome atual",
    rename_new: "novo nome",
    hint_confirm_rename: "renomear",
    hint_cancel: "cancelar",
    all_sorted: "▓▓ tudo organizado ▓▓",
    stat_moved: "movidos",
    stat_skipped: "pulados",
    stat_total: "total",
    done_back: "◀ voltar [z]",
    new_session: "nova sessão [n]",
    quit: "sair [q]",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_round_trip_through_toml_names() {
        #[derive(Serialize, Deserialize)]
        struct Wrapper {
            lang: Lang,
        }
        let text = toml::to_string(&Wrapper { lang: Lang::PtBr }).unwrap();
        assert_eq!(text.trim(), r#"lang = "pt-BR""#);
        let back: Wrapper = toml::from_str(&text).unwrap();
        assert_eq!(back.lang, Lang::PtBr);
    }

    #[test]
    fn formatted_texts_follow_each_language() {
        assert_eq!((EN.counts)(2, 1), "moved 2 · skipped 1");
        assert_eq!((PT_BR.counts)(2, 1), "movidos 2 · pulados 1");
        assert_eq!(Lang::En.next(), Lang::PtBr);
        assert_eq!(Lang::PtBr.next(), Lang::En);
    }
}
