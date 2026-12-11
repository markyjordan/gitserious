use std::io;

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

/// A terminal the session can lend to Git, signing agents, and hooks.
pub(crate) trait Suspend {
    /// Runs `operation` on a normal terminal, then resumes the same UI.
    fn suspended<T>(&mut self, operation: impl FnOnce() -> T) -> io::Result<T>;
}

impl Suspend for DefaultTerminal {
    fn suspended<T>(&mut self, operation: impl FnOnce() -> T) -> io::Result<T> {
        InputModes::disable()?;
        self.show_cursor()?;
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
        self.resize(self.size()?.into())?;
        Ok(result)
    }
}
