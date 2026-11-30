use std::ffi::OsString;
use std::io::{self, IsTerminal};

/// Set to anything but empty or `0`, it keeps gitserious out of the TUI on a terminal.
const OPT_OUT: &str = "GITSERIOUS_NO_TUI";

/// Whether this session may open the TUI: stdin and stdout are both terminals, and the user has
/// not opted out.
pub fn interactive() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal() && !opted_out(std::env::var_os(OPT_OUT))
}

fn opted_out(value: Option<OsString>) -> bool {
    value.is_some_and(|value| !value.is_empty() && value != "0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_value_but_empty_or_zero_opts_out() {
        for (value, expected) in [
            (None, false),
            (Some(""), false),
            (Some("0"), false),
            (Some("1"), true),
            (Some("true"), true),
            (Some("00"), true),
            (Some(" "), true),
        ] {
            assert_eq!(opted_out(value.map(OsString::from)), expected, "{value:?}");
        }
    }
}
