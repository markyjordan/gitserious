pub(crate) mod clipboard;
pub(crate) mod clock;
pub(crate) mod host;
pub(crate) mod terminal;

use std::io::{self, IsTerminal};
use std::ops::ControlFlow;

use gitserious_manpage::ManPage;

use self::clipboard::{Clipboard, SystemClipboard};
use self::host::HostContext;
use self::terminal::Suspend;
use crate::shell::{Capabilities, InitialPage, Root, SessionEffect};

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
        terminal::run(|terminal| {
            let mut root = Root::new(self.start, capabilities, self.help, host);
            loop {
                terminal.draw(|frame| root.render(frame))?;
                let event = ratatui::crossterm::event::read()?;
                if let Some(effect) = root.session_event(event, capabilities)
                    && execute(effect, &mut root, capabilities, terminal, &mut clipboard)?
                        .is_break()
                {
                    return Ok(());
                }
            }
        })
        .map_err(|error| format!("interactive shell failed: {error}"))
    }
}

/// Runs `effect`, lending `terminal` to Git where hooks, signing, or an editor may prompt,
/// and hands what Git answered back to `root`. Breaks when the session ends.
pub(crate) fn execute(
    effect: SessionEffect,
    root: &mut Root,
    capabilities: Capabilities<'_>,
    terminal: &mut impl Suspend,
    clipboard: &mut impl Clipboard,
) -> io::Result<ControlFlow<()>> {
    match effect {
        SessionEffect::Quit => return Ok(ControlFlow::Break(())),
        SessionEffect::SubmitCommit(authored) => {
            let result = terminal.suspended(|| capabilities.commit.submit_commit(&authored))?;
            root.conclude_submission(result, capabilities);
        }
        SessionEffect::EditPolicy => {
            let edited = terminal.suspended(|| capabilities.commit.edit_policy())?;
            root.conclude_policy_edit(edited, capabilities);
        }
        SessionEffect::Copy(text) => clipboard.copy(&text)?,
    }
    Ok(ControlFlow::Continue(()))
}
