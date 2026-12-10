//! Paths as screens show them: whole, wrapped after a separator rather than inside a name, or
//! shortened to `~` and cut from the start.

use std::path::{Path, PathBuf};

use ratatui::text::Span;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(crate) fn home_directory() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
}

pub(crate) fn home_relative(path: &Path, home: Option<&Path>) -> String {
    // A HOME of `/` would turn every absolute path into `~/...`.
    match home
        .filter(|home| home.parent().is_some())
        .and_then(|home| path.strip_prefix(home).ok())
    {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

pub(crate) fn keep_end(text: &str, width: usize) -> String {
    if Span::raw(text).width() <= width {
        return text.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let mut kept = Vec::new();
    let mut used = 1;
    for grapheme in text.graphemes(true).rev() {
        used += Span::raw(grapheme).width();
        if used > width {
            break;
        }
        kept.push(grapheme);
    }
    std::iter::once("…").chain(kept.into_iter().rev()).collect()
}

/// `path` in lines at most `width` columns wide, each break after a separator. A name wider
/// than `width` is the only thing cut inside.
pub(crate) fn path_lines(path: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    for part in path.split_inclusive(['/', '\\']) {
        if !line.is_empty() && line.width() + part.width() > width {
            lines.push(std::mem::take(&mut line));
        }
        for character in part.chars() {
            if line.width() + character.to_string().width() > width {
                lines.push(std::mem::take(&mut line));
            }
            line.push(character);
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use std::path::MAIN_SEPARATOR;

    use super::*;

    #[test]
    fn a_path_breaks_after_separators_and_cuts_only_a_name_too_wide_to_fit() {
        assert_eq!(
            path_lines("/Users/marky/Documents/projects/gitserious", 20),
            ["/Users/marky/", "Documents/projects/", "gitserious"]
        );
        assert_eq!(
            path_lines(r"C:\Users\marky\gitserious", 12),
            [r"C:\Users\", r"marky\", "gitserious"]
        );
        assert_eq!(
            path_lines("/a-very-long-name", 8),
            ["/", "a-very-l", "ong-name"]
        );
        assert_eq!(path_lines("/short", 20), ["/short"]);
        assert_eq!(path_lines("", 20), [""]);
    }

    #[test]
    fn a_file_under_home_reads_from_tilde() {
        let path = Path::new("/home/tester/.config/gitserious/config.toml");
        assert_eq!(
            home_relative(path, Some(Path::new("/home/tester"))),
            format!("~{MAIN_SEPARATOR}.config/gitserious/config.toml")
        );
        assert_eq!(
            home_relative(path, Some(Path::new("/home/test"))),
            path.display().to_string()
        );
        assert_eq!(home_relative(path, None), path.display().to_string());
        assert_eq!(
            home_relative(path, Some(Path::new("/"))),
            path.display().to_string()
        );
    }

    #[test]
    fn a_long_path_keeps_its_end() {
        assert_eq!(keep_end("~/config.toml", 13), "~/config.toml");
        assert_eq!(keep_end("~/config.toml", 12), "…config.toml");
        assert_eq!(keep_end("~/config.toml", 1), "…");
        assert_eq!(keep_end("~/config.toml", 0), "");
        assert_eq!(keep_end("/日本/a", 4), "…/a");
    }
}
