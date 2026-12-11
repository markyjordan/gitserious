use std::io::{self, IsTerminal};

use gitserious_manpage::ManPage;

use crate::clipboard::{Clipboard, SystemClipboard};
use crate::host::HostContext;
use crate::root::{Capabilities, InitialPage, Root, SessionEffect};

/// Unified Home, Commit, Config, and Help terminal adapter.
#[derive(Clone, Debug)]
pub struct RatatuiInteractiveUi {
    start: InitialPage,
    help: Vec<ManPage>,
}

impl RatatuiInteractiveUi {
    /// Opens at `start`, with `help` as the pages of the Help section.
    #[must_use]
    pub const fn at(start: InitialPage, help: Vec<ManPage>) -> Self {
        Self { start, help }
    }

    /// Runs the session on `capabilities` until the user quits.
    pub fn run(self, capabilities: Capabilities<'_>) -> Result<(), String> {
        // A backup for library callers. The executable decides whether to open the TUI and
        // refuses before it gets here.
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err("interactive shell requires an interactive terminal".into());
        }
        let host = HostContext::system();
        let mut clipboard = SystemClipboard;
        crate::runtime::run(|terminal| {
            let mut root = Root::new(self.start, capabilities, self.help, host);
            loop {
                terminal.draw(|frame| root.render(frame))?;
                let event = ratatui::crossterm::event::read()?;
                match root.session_event(event, capabilities) {
                    Some(SessionEffect::Quit) => return Ok(()),
                    Some(SessionEffect::SubmitCommit(authored)) => {
                        root.submit(terminal, authored, capabilities)?
                    }
                    Some(SessionEffect::EditPolicy) => root.edit_policy(terminal, capabilities)?,
                    Some(SessionEffect::Copy(text)) => clipboard.copy(&text)?,
                    None => {}
                }
            }
        })
        .map_err(|error| format!("interactive shell failed: {error}"))
    }
}
