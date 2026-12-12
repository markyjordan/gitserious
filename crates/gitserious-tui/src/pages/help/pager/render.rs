use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Padding, Paragraph};

use super::Pager;
use super::search::Search;
use crate::ui::theme::{search_current_style, search_match_style};

impl Pager {
    /// Draws the lines `lines` lays out at the text's width, scrolled, with every match of a
    /// search highlighted and the selection reversed. A search typed or open takes the bottom
    /// row for its query.
    pub(crate) fn render<'a>(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        lines: impl FnOnce(u16) -> Vec<Line<'a>>,
    ) {
        let inner = Block::new().padding(Padding::new(2, 2, 0, 0)).inner(area);
        let searching = !matches!(self.search, Search::Closed);
        let [text, prompt] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(u16::from(searching))])
                .areas(inner);
        self.height = text.height;
        self.pane = area;
        self.text = text;
        let lines = lines(text.width);
        self.lines = lines.iter().map(ToString::to_string).collect();
        self.search.rematch(&self.lines);
        self.scroll = self.scroll.min(self.end());
        frame.render_widget(Paragraph::new(lines).scroll((self.scroll, 0)), text);
        if let Some(query) = self.search.prompt() {
            frame.render_widget(Paragraph::new(query), prompt);
        }
        let buffer = frame.buffer_mut();
        let rows = usize::from(self.scroll)..usize::from(self.scroll) + usize::from(text.height);
        for ((line, columns), current) in self.search.matches() {
            if !rows.contains(line) {
                continue;
            }
            let y = text.y + u16::try_from(line - rows.start).unwrap_or(u16::MAX);
            let style = if current {
                search_current_style()
            } else {
                search_match_style()
            };
            for column in columns.clone().take_while(|column| *column < text.width) {
                buffer[(text.x + column, y)].set_style(style);
            }
        }
        for (row, y) in rows.zip(text.y..text.bottom()) {
            let width = self
                .lines
                .get(row)
                .map_or(0, |line| Span::raw(line).width());
            for (column, x) in (0..).zip(text.x..text.right()) {
                if usize::from(column) < width && self.selection.contains((row, column)) {
                    buffer[(x, y)].modifier.insert(Modifier::REVERSED);
                }
            }
        }
    }
}
