use std::io::{self, Write};
use std::process::{Command, Stdio};

use ratatui::DefaultTerminal;
use ratatui::crossterm::{
    event::{
        DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange, EnableMouseCapture,
    },
    execute,
    terminal::{EnterAlternateScreen, enable_raw_mode},
};

/// Additional input modes are scoped to the terminal runtime, including unwinding.
struct InputModes;
impl InputModes {
    fn enable() -> io::Result<Self> {
        // Focus reports let pages reread Git after the user works in another pane. tmux sends
        // them only with `focus-events on`, so `r` stays.
        execute!(
            io::stdout(),
            EnableMouseCapture,
            EnableBracketedPaste,
            EnableFocusChange
        )?;
        Ok(Self)
    }
    fn disable() -> io::Result<()> {
        execute!(
            io::stdout(),
            DisableFocusChange,
            DisableBracketedPaste,
            DisableMouseCapture
        )
    }
}
impl Drop for InputModes {
    fn drop(&mut self) {
        let _ = Self::disable();
    }
}

/// Ends the process on a terminal hangup even when the launcher ignored SIGHUP. crossterm 0.29
/// rereads a hung-up terminal forever instead of returning an error, so the session loop would
/// spin at full CPU. Nothing is left to restore on a terminal that is gone.
#[cfg(unix)]
struct Hangup(signal_hook::SigId);
#[cfg(unix)]
impl Hangup {
    fn watch() -> io::Result<Self> {
        let always = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        signal_hook::flag::register_conditional_default(signal_hook::consts::SIGHUP, always)
            .map(Self)
    }
}
#[cfg(unix)]
impl Drop for Hangup {
    fn drop(&mut self) {
        signal_hook::low_level::unregister(self.0);
    }
}

pub(crate) fn run<T>(
    operation: impl FnOnce(&mut DefaultTerminal) -> io::Result<T>,
) -> io::Result<T> {
    #[cfg(unix)]
    let _hangup = Hangup::watch()?;
    ratatui::run(|terminal| {
        let _modes = InputModes::enable()?;
        operation(terminal)
    })
}

/// The platform's clipboard tools, tried in order until one takes the text.
#[cfg(target_os = "macos")]
const CLIPBOARD_TOOLS: &[&[&str]] = &[&["pbcopy"]];
#[cfg(windows)]
const CLIPBOARD_TOOLS: &[&[&str]] = &[&["clip"]];
#[cfg(not(any(target_os = "macos", windows)))]
const CLIPBOARD_TOOLS: &[&[&str]] = &[
    &["wl-copy"],
    &["xclip", "-selection", "clipboard"],
    &["xsel", "--clipboard", "--input"],
];

/// Puts `text` on the system clipboard through the platform's tool, and on the terminal's
/// through OSC 52. Terminals apply OSC 52 unevenly, but it is the only way a copy over SSH
/// reaches the local clipboard.
pub(crate) fn copy(text: &str) -> io::Result<()> {
    CLIPBOARD_TOOLS.iter().any(|tool| copied_with(tool, text));
    let mut stdout = io::stdout();
    stdout.write_all(osc52(text).as_bytes())?;
    stdout.flush()
}

fn copied_with(tool: &[&str], text: &str) -> bool {
    let Some((program, arguments)) = tool.split_first() else {
        return false;
    };
    Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(text.as_bytes())?;
            }
            child.wait()
        })
        .is_ok_and(|status| status.success())
}

fn osc52(text: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::new();
    for chunk in text.as_bytes().chunks(3) {
        let bytes = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let group = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for index in 0..4 {
            encoded.push(if index <= chunk.len() {
                char::from(ALPHABET[(group >> (18 - 6 * index) & 0x3F) as usize])
            } else {
                '='
            });
        }
    }
    format!("\x1b]52;c;{encoded}\x07")
}

/// Let Git, signing agents, and hooks use a normal terminal, then resume the same UI.
pub(crate) fn suspended<T>(
    terminal: &mut DefaultTerminal,
    operation: impl FnOnce() -> T,
) -> io::Result<T> {
    InputModes::disable()?;
    terminal.show_cursor()?;
    ratatui::restore();
    let result = operation();
    enable_raw_mode()?;
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste,
        EnableFocusChange
    )?;
    // Fullscreen resize resets both buffers without a cursor-position query. A bare PTY
    // need not answer terminal device-status reports, and Git may have moved the cursor.
    terminal.resize(terminal.size()?.into())?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::osc52;

    #[test]
    fn osc52_sets_the_clipboard_to_base64_text() {
        for (text, encoded) in [
            ("", ""),
            ("a", "YQ=="),
            ("ab", "YWI="),
            ("abc", "YWJj"),
            ("gitserious help\n", "Z2l0c2VyaW91cyBoZWxwCg=="),
        ] {
            assert_eq!(osc52(text), format!("\x1b]52;c;{encoded}\x07"), "{text:?}");
        }
    }
}
