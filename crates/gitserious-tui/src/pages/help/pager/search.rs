use std::ops::Range;

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::ui::theme::theme;

/// A match: its line from the top, then the columns of the cells it covers.
pub(super) type Match = (usize, Range<u16>);

/// Where a search of the lines stands.
#[derive(Debug, Default)]
pub(super) enum Search {
    #[default]
    Closed,
    /// A query being typed, which matches nothing yet.
    Typing(String),
    /// A query submitted before the first layout, resolved once lines are drawn.
    Pending { query: String, from: usize },
    /// A submitted query that matched nothing; waits for Return to clear.
    NotFound,
    /// A query searched for, every match of it in the lines last drawn, and the current one.
    Open {
        query: String,
        matches: Vec<Match>,
        current: usize,
    },
}

impl Search {
    /// The search for `query` in `lines`, current on its first match from line `from` on, or on
    /// its first match when none follows. An empty query closes the search, and a query with no
    /// matches waits for Return to clear.
    pub(super) fn open(query: String, lines: &[String], from: usize) -> Self {
        if query.is_empty() {
            return Self::Closed;
        }
        if lines.is_empty() {
            return Self::Pending { query, from };
        }
        let matches = find(lines, &query);
        if matches.is_empty() {
            return Self::NotFound;
        }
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

    pub(super) fn not_found(&self) -> bool {
        matches!(self, Self::NotFound)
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
        match self {
            Self::Pending { query, from } if !lines.is_empty() => {
                *self = Self::open(std::mem::take(query), lines, *from);
            }
            Self::Open {
                query,
                matches,
                current,
            } => {
                *matches = find(lines, query);
                *current = (*current).min(matches.len().saturating_sub(1));
            }
            Self::Closed | Self::Typing(_) | Self::Pending { .. } | Self::NotFound => {}
        }
    }

    pub(super) fn current(&self) -> Option<&Match> {
        match self {
            Self::Open {
                matches, current, ..
            } => matches.get(*current),
            Self::Closed | Self::Typing(_) | Self::Pending { .. } | Self::NotFound => None,
        }
    }

    /// Every match, each with whether it is the current one.
    pub(super) fn matches(&self) -> impl Iterator<Item = (&Match, bool)> {
        let (matches, current) = match self {
            Self::Open {
                matches, current, ..
            } => (matches.as_slice(), *current),
            Self::Closed | Self::Typing(_) | Self::Pending { .. } | Self::NotFound => (&[][..], 0),
        };
        matches
            .iter()
            .enumerate()
            .map(move |(index, found)| (found, index == current))
    }

    /// The line under the text while a search is typed, missing, or open: the query with a
    /// cursor while typing, `Pattern not found  (press RETURN)` on a miss, and where the
    /// current match stands after.
    pub(super) fn prompt(&self) -> Option<Line<'static>> {
        let text = Style::new().fg(theme().text);
        let dim = Style::new().fg(theme().dim);
        match self {
            Self::Closed | Self::Pending { .. } => None,
            Self::Typing(query) => Some(Line::from(vec![
                Span::styled(format!("/{query}"), text),
                Span::styled(" ", text.add_modifier(Modifier::REVERSED)),
            ])),
            Self::NotFound => Some(Line::from(Span::styled(
                "Pattern not found  (press RETURN)",
                Style::new().fg(theme().ground).bg(theme().text),
            ))),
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

#[cfg(test)]
mod tests {
    use super::{Match, Search};

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|line| (*line).to_owned()).collect()
    }

    fn matches(search: &Search) -> Vec<Match> {
        search.matches().map(|(found, _)| found.clone()).collect()
    }

    fn current(search: &Search) -> Option<Match> {
        search.current().cloned()
    }

    #[test]
    fn a_lowercase_query_ignores_case_and_an_uppercase_letter_makes_it_exact() {
        let text = lines(&["Library library LIBRARY"]);
        let all = Search::open("library".into(), &text, 0);
        assert_eq!(matches(&all), [(0, 0..7), (0, 8..15), (0, 16..23)]);
        let exact = Search::open("Library".into(), &text, 0);
        assert_eq!(matches(&exact), [(0, 0..7)]);
    }

    #[test]
    fn every_match_is_found_in_reading_order_in_screen_cells() {
        let text = lines(&["aa aa", "", "→ aaa", "none"]);
        let search = Search::open("aa".into(), &text, 0);
        assert_eq!(
            matches(&search),
            [(0, 0..2), (0, 3..5), (2, 2..4)],
            "matches do not overlap, and the arrow takes one cell"
        );
        assert!(matches(&Search::open("zz".into(), &text, 0)).is_empty());
    }

    #[test]
    fn a_search_starts_at_the_first_match_from_its_line_and_wraps_to_the_first() {
        let text = lines(&["one", "two", "one", "two"]);
        assert_eq!(
            current(&Search::open("one".into(), &text, 1)),
            Some((2, 0..3))
        );
        assert_eq!(
            current(&Search::open("one".into(), &text, 3)),
            Some((0, 0..3)),
            "no match below wraps to the first"
        );
    }

    #[test]
    fn next_wraps_from_the_last_match_to_the_first_and_previous_back() {
        let text = lines(&["one", "two", "one", "one"]);
        let mut search = Search::open("one".into(), &text, 0);
        let mut visited = Vec::new();
        for _ in 0..4 {
            visited.push(current(&search));
            search.step(true);
        }
        assert_eq!(
            visited,
            [
                Some((0, 0..3)),
                Some((2, 0..3)),
                Some((3, 0..3)),
                Some((0, 0..3))
            ]
        );
        search.step(false);
        assert_eq!(current(&search), Some((0, 0..3)), "back from the second");
        search.step(false);
        assert_eq!(
            current(&search),
            Some((3, 0..3)),
            "previous wraps from the first match to the last"
        );
    }

    #[test]
    fn an_empty_query_closes_the_search() {
        let search = Search::open(String::new(), &lines(&["text"]), 0);
        assert!(matches!(search, Search::Closed));
    }

    #[test]
    fn a_missing_query_waits_for_return_with_the_less_prompt() {
        let search = Search::open("missing".into(), &lines(&["text"]), 0);
        assert!(search.not_found());
        assert_eq!(
            search.prompt().map(|line| line.to_string()).as_deref(),
            Some("Pattern not found  (press RETURN)")
        );
    }

    #[test]
    fn rewrapped_lines_move_the_matches_and_keep_the_current_place() {
        let mut search = Search::open("cat".into(), &lines(&["a cat and a cat"]), 0);
        search.step(true);
        search.rematch(&lines(&["a cat and", "a cat"]));
        assert_eq!(matches(&search), [(0, 2..5), (1, 2..5)]);
        assert_eq!(current(&search), Some((1, 2..5)), "still the second match");
        search.rematch(&lines(&["a cat and a dog"]));
        assert_eq!(
            current(&search),
            Some((0, 2..5)),
            "a lost match leaves the last one current"
        );
    }
}
