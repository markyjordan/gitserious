use std::io::{self, IsTerminal};

/// Whether this session may open the TUI: stdin and stdout are both terminals.
pub fn interactive() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}
