//! Starting the external preview tools (`pdftoppm`, `ffmpeg`).

use std::process::Command;

/// `Command` for an external tool that never opens a window of its own. A
/// Windows GUI app has no console, so each console program it starts would
/// otherwise flash a new console window, once per preview.
///
/// ```ignore
/// let output = tool_command("pdftoppm").arg("-v").output();
/// ```
pub(crate) fn tool_command(program: &str) -> Command {
    let mut command = Command::new(program);
    hide_console(&mut command);
    command
}

#[cfg(windows)]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    /// `CREATE_NO_WINDOW` from the Win32 process creation flags.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_command: &mut Command) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_command_runs_the_named_program() {
        assert_eq!(tool_command("ffmpeg").get_program(), "ffmpeg");
    }
}
