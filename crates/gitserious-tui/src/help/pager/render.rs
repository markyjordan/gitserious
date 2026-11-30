use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Padding, Paragraph};

use super::Pager;

impl Pager {
    /// Draws the lines `lines` lays out at the text's width, scrolled, with the selection
    /// reversed.
    pub(crate) fn render<'a>(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        lines: impl FnOnce(u16) -> Vec<Line<'a>>,
    ) {
        let text = Block::new().padding(Padding::new(1, 1, 1, 0)).inner(area);
        self.height = text.height;
        self.pane = area;
        self.text = text;
        let lines = lines(text.width);
        let maximum = lines.len().saturating_sub(usize::from(text.height));
        self.scroll = self.scroll.min(u16::try_from(maximum).unwrap_or(u16::MAX));
        self.lines = lines.iter().map(ToString::to_string).collect();
        frame.render_widget(Paragraph::new(lines).scroll((self.scroll, 0)), text);
        let buffer = frame.buffer_mut();
        for (row, y) in (usize::from(self.scroll)..).zip(text.y..text.bottom()) {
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
