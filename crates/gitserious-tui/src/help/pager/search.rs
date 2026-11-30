use std::ops::Range;

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::theme::theme;

/// A match: its line from the top, then the columns of the cells it covers.
pub(super) type Match = (usize, Range<u16>);

/// Where a search of the lines stands.
#[derive(Debug, Default)]
pub(super) enum Search {
    #[default]
    Closed,
    /// A query being typed, which matches nothing yet.
    Typing(String),
    /// A query searched for, every match of it in the lines last drawn, and the current one.
    Open {
        query: String,
        matches: Vec<Match>,
        current: usize,
    },
}

impl Search {
    /// The search for `query` in `lines`, current on its first match from line `from` on, or on
    /// its first match when none follows. An empty query closes the search.
    pub(super) fn open(query: String, lines: &[String], from: usize) -> Self {
        if query.is_empty() {
            return Self::Closed;
        }
        let matches = find(lines, &query);
        let current = matches
            .iter()
            .position(|(line, _)| *line >= from)
            .unwrap_or(0);
        Self::Open {
            query,
            matches,
            current,
        }
    }

    pub(super) fn typing(&self) -> bool {
        matches!(self, Self::Typing(_))
    }

    /// Moves to the next match, or the previous one, wrapping past either end.
    pub(super) fn step(&mut self, forward: bool) {
        if let Self::Open {
            matches, current, ..
        } = self
            && !matches.is_empty()
        {
            let count = matches.len();
            *current = if forward {
                (*current + 1) % count
            } else {
                (*current + count - 1) % count
            };
        }
    }

    /// Finds the query again in `lines`, which rewrap when the width changes, keeping the
    /// current match's place in the order.
    pub(super) fn rematch(&mut self, lines: &[String]) {
        if let Self::Open {
            query,
            matches,
            current,
        } = self
        {
            *matches = find(lines, query);
            *current = (*current).min(matches.len().saturating_sub(1));
        }
    }

    pub(super) fn current(&self) -> Option<&Match> {
        match self {
            Self::Open {
                matches, current, ..
            } => matches.get(*current),
            Self::Closed | Self::Typing(_) => None,
        }
    }

    /// Every match, each with whether it is the current one.
    pub(super) fn matches(&self) -> impl Iterator<Item = (&Match, bool)> {
        let (matches, current) = match self {
            Self::Open {
                matches, current, ..
            } => (matches.as_slice(), *current),
            Self::Closed | Self::Typing(_) => (&[][..], 0),
        };
        matches
            .iter()
            .enumerate()
            .map(move |(index, found)| (found, index == current))
    }

    /// The line under the text while a search is typed or open: the query, with a cursor while
    /// typing and where the current match stands after.
    pub(super) fn prompt(&self) -> Option<Line<'static>> {
        let text = Style::new().fg(theme().text);
        let dim = Style::new().fg(theme().dim);
        match self {
            Self::Closed => None,
            Self::Typing(query) => Some(Line::from(vec![
                Span::styled(format!("/{query}"), text),
                Span::styled(" ", text.add_modifier(Modifier::REVERSED)),
            ])),
            Self::Open {
                query,
                matches,
                current,
            } => {
                let place = if matches.is_empty() {
                    "no matches".to_owned()
                } else {
                    format!("{} of {}", current + 1, matches.len())
                };
                Some(Line::from(vec![
                    Span::styled(format!("/{query}"), text),
                    Span::styled(format!("  {place}"), dim),
                ]))
            }
        }
    }
}

/// Every match of `query` in `lines`, in reading order and not overlapping. A query with an
/// uppercase letter matches case exactly, and one without ignores case.
fn find(lines: &[String], query: &str) -> Vec<Match> {
    let exact = query.chars().any(char::is_uppercase);
    let fold = |character: char| -> char {
        if exact {
            character
        } else {
            character.to_lowercase().next().unwrap_or(character)
        }
    };
    let query: Vec<char> = query.chars().map(fold).collect();
    let mut found = Vec::new();
    if query.is_empty() {
        return found;
    }
    for (row, line) in lines.iter().enumerate() {
        let mut column: u16 = 0;
        let cells: Vec<(char, u16, u16)> = line
            .chars()
            .map(|character| {
                let width =
                    u16::try_from(Span::raw(character.to_string()).width()).unwrap_or(u16::MAX);
                let cell = (fold(character), column, width);
                column = column.saturating_add(width);
                cell
            })
            .collect();
        let mut start = 0;
        while start + query.len() <= cells.len() {
            let window = &cells[start..start + query.len()];
            if window
                .iter()
                .zip(&query)
                .all(|((character, ..), wanted)| character == wanted)
            {
                let (_, first, _) = window[0];
                let (_, last, width) = window[window.len() - 1];
                found.push((row, first..last.saturating_add(width)));
                start += query.len();
            } else {
                start += 1;
            }
        }
    }
    found
}
