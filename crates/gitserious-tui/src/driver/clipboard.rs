//! Copying text for the user to paste, through the platform's tool and the terminal.

use std::io::{self, Write};
use std::process::{Command, Stdio};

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

/// Where copied text goes for the user to paste.
pub(crate) trait Clipboard {
    fn copy(&mut self, text: &str) -> io::Result<()>;
}

/// The system clipboard through the platform's tool, and the terminal's through OSC 52.
/// Terminals apply OSC 52 unevenly, but it is the only way a copy over SSH reaches the local
/// clipboard.
pub(crate) struct SystemClipboard;

impl Clipboard for SystemClipboard {
    fn copy(&mut self, text: &str) -> io::Result<()> {
        CLIPBOARD_TOOLS.iter().any(|tool| copied_with(tool, text));
        let mut stdout = io::stdout();
        stdout.write_all(osc52(text).as_bytes())?;
        stdout.flush()
    }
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
