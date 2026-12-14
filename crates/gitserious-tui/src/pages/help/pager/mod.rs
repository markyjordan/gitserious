use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;

use crate::ui::chrome::frame::Hint;

mod render;
mod search;
mod selection;
#[cfg(test)]
mod tests;

use search::Search;
use selection::{Cell, Selection};

/// Lines to read: where they scroll to, what the mouse selects of them, what copies, and what
/// a search finds in them.
#[derive(Debug, Default)]
pub(crate) struct Pager {
    scroll: u16,
    /// Content rows visible in the last render, which one page key moves.
    height: u16,
    /// The area of the last render, for mouse hits.
    pane: Rect,
    /// Where the last render drew the text, and the text of each line.
    text: Rect,
    lines: Vec<String>,
    selection: Selection,
    search: Search,
}

impl Pager {
    /// Back to the top, with nothing selected or searched.
    pub(crate) fn reset(&mut self) {
        self.scroll = 0;
        self.selection = Selection::None;
        self.search = Search::Closed;
    }

    /// Whether the pager takes `key` before its holder's keys: every key while a query is typed
    /// or waiting for Return after a miss, `/` to start one, and n, N and esc while a search is
    /// open.
    pub(crate) fn captures(&self, key: &KeyEvent) -> bool {
        match self.search {
            Search::Closed | Search::Pending { .. } => key.code == KeyCode::Char('/'),
            Search::Typing(_) | Search::NotFound => true,
            Search::Open { .. } => {
                matches!(key.code, KeyCode::Char('/' | 'n' | 'N') | KeyCode::Esc)
            }
        }
    }

    /// Whether the pager takes every key (while a query is typed or after a miss).
    pub(crate) fn capturing(&self) -> bool {
        self.search.typing() || self.search.not_found()
    }

    /// Whether a search is open, whose matches n and N step through and esc closes.
    pub(crate) fn searching(&self) -> bool {
        matches!(self.search, Search::Open { .. })
    }

    /// Drops a query being typed or a not-found prompt, keeping a search already made.
    pub(crate) fn dismiss_prompt(&mut self) {
        if self.capturing() {
            self.search = Search::Closed;
        }
    }

    pub(crate) fn key(&mut self, key: KeyEvent) {
        if self.search.not_found() {
            if matches!(key.code, KeyCode::Enter | KeyCode::Esc) {
                self.search = Search::Closed;
            }
            return;
        }
        if let Search::Typing(query) = &mut self.search {
            match key.code {
                KeyCode::Enter => {
                    let from = usize::from(self.scroll);
                    self.search = Search::open(std::mem::take(query), &self.lines, from);
                    self.reveal();
                }
                KeyCode::Esc => self.search = Search::Closed,
                KeyCode::Backspace => {
                    query.pop();
                }
                KeyCode::Char(character)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    query.push(character);
                }
                _ => {}
            }
            return;
        }
        let screen = self.height.max(1);
        let scroll = match key.code {
            KeyCode::Char('/') => {
                self.search = Search::Typing(String::new());
                return;
            }
            KeyCode::Char(next @ ('n' | 'N')) => {
                self.search.step(next == 'n');
                return self.reveal();
            }
            KeyCode::Esc => {
                self.search = Search::Closed;
                return;
            }
            KeyCode::Up | KeyCode::Char('k') => self.scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Enter => self.scroll.saturating_add(1),
            KeyCode::PageUp | KeyCode::Char('b') => self.scroll.saturating_sub(screen),
            KeyCode::PageDown | KeyCode::Char(' ') => self.scroll.saturating_add(screen),
            KeyCode::Home | KeyCode::Char('g') => 0,
            KeyCode::End | KeyCode::Char('G') => self.end(),
            _ => return,
        };
        self.scroll = scroll.min(self.end());
    }

    /// Scrolls the current match to the top when it is off screen, as far as the last line lets.
    fn reveal(&mut self) {
        let Some(&(line, _)) = self.search.current() else {
            return;
        };
        let top = usize::from(self.scroll);
        if !(top..top + usize::from(self.height.max(1))).contains(&line) {
            self.scroll = u16::try_from(line).unwrap_or(u16::MAX).min(self.end());
        }
    }

    /// The scroll that shows the last line at the bottom of the last render.
    fn end(&self) -> u16 {
        let maximum = self.lines.len().saturating_sub(usize::from(self.height));
        u16::try_from(maximum).unwrap_or(u16::MAX)
    }

    /// Whether the last render covered `column` and `row`.
    pub(crate) fn contains(&self, column: u16, row: u16) -> bool {
        self.pane.contains((column, row).into())
    }

    /// A press on the pager starts a selection, and one elsewhere clears it. Dragging selects,
    /// and dragging past the top or bottom scrolls a line.
    pub(crate) fn mouse(&mut self, mouse: MouseEvent) {
        let (column, row) = (mouse.column, mouse.row);
        match (mouse.kind, self.selection) {
            (MouseEventKind::Down(MouseButton::Left), _) => {
                self.selection = if self.contains(column, row) {
                    Selection::Pressed(self.cell(column, row))
                } else {
                    Selection::None
                };
            }
            (
                MouseEventKind::Drag(MouseButton::Left),
                Selection::Pressed(anchor) | Selection::Spans { anchor, .. },
            ) => {
                let head = self.cell(column, row);
                self.selection = Selection::Spans {
                    anchor,
                    head,
                    copied: false,
                };
            }
            (MouseEventKind::Up(MouseButton::Left), Selection::Pressed(_)) => {
                self.selection = Selection::None;
            }
            _ => {}
        }
    }

    /// The text cell nearest `column` and `row`, after scrolling a line toward a row past the
    /// text's top or bottom.
    fn cell(&mut self, column: u16, row: u16) -> Cell {
        let text = self.text;
        let last = text.bottom().saturating_sub(1).max(text.y);
        if row < text.y {
            self.scroll = self.scroll.saturating_sub(1);
        } else if row > last {
            self.scroll = (self.scroll + 1).min(self.end());
        }
        let right = text.right().saturating_sub(1).max(text.x);
        (
            usize::from(self.scroll + (row.clamp(text.y, last) - text.y)),
            column.clamp(text.x, right) - text.x,
        )
    }

    /// The selected text, one line per line, which marks the selection copied.
    pub(crate) fn copy(&mut self) -> Option<String> {
        self.selection.copy(&self.lines)
    }

    /// The holder's `back` key first, then the reading keys and `/`, which a crowded footer drops
    /// first. Typing a query offers only searching and cancelling.
    pub(crate) fn hints(&self, back: Hint) -> Vec<Hint> {
        if self.search.typing() {
            return vec![Hint::new("enter", "search"), Hint::new("esc", "cancel")];
        }
        if self.search.not_found() {
            return vec![Hint::new("enter", "continue")];
        }
        let mut hints = vec![
            back,
            Hint::new("↑↓/jk", "scroll"),
            Hint::new("b/space", "screen"),
            Hint::new("g/G", "top/end"),
        ];
        if matches!(self.search, Search::Open { .. }) {
            hints.extend([Hint::new("n/N", "match"), Hint::new("esc", "close")]);
        }
        hints.push(Hint::new("/", "search"));
        hints
    }

    /// Copying, while something is selected.
    pub(crate) fn copy_hint(&self) -> Option<Hint> {
        match self.selection {
            Selection::Spans { copied: false, .. } => Some(Hint::new("ctrl+c", "copy")),
            Selection::Spans { copied: true, .. } => Some(Hint::new("ctrl+c", "copied")),
            Selection::None | Selection::Pressed(_) => None,
        }
    }
}
