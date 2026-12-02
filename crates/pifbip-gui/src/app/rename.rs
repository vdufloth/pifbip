//! Rename dialog state (Ctrl+R): renames the selected destination folder in
//! place, so a typo'd or vague folder name can be fixed without leaving the
//! sorting screen.

use iced::widget::Id;

pub const RENAME_INPUT_ID: Id = Id::new("rename-input");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameDialog {
    /// The folder being renamed, as listed in the destination.
    pub current: String,
    /// The new name being typed; starts as the current one.
    pub input: String,
    /// Why the last attempt failed; the dialog stays open to fix the name.
    pub error: Option<String>,
    /// The name sent to the session while the rename runs. The dialog is
    /// frozen until it ends, so the result always matches what was sent.
    pub pending: Option<String>,
}

impl RenameDialog {
    pub fn open(current: String) -> Self {
        Self {
            input: current.clone(),
            current,
            error: None,
            pending: None,
        }
    }

    /// The name to rename to, or `None` when it would not change anything.
    /// An empty name is passed on so the session explains why it is refused.
    ///
    /// ```ignore
    /// assert_eq!(RenameDialog::open("a".into()).wanted(), None);
    /// ```
    pub fn wanted(&self) -> Option<String> {
        let new = self.input.trim();
        (new != self.current).then(|| new.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_name_needs_no_rename() {
        let mut dialog = RenameDialog::open("photos".into());
        assert_eq!(dialog.wanted(), None);
        dialog.input = "  photos ".into();
        assert_eq!(dialog.wanted(), None);
        dialog.input = " pics ".into();
        assert_eq!(dialog.wanted().as_deref(), Some("pics"));
    }
}
