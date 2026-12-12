use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::widgets::{Block, Clear};

/// A `width` by `height` rectangle in the middle of `area`, no wider than `area`.
pub(crate) fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let [row] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);
    let [rect] = Layout::horizontal([Constraint::Length(width.min(area.width))])
        .flex(Flex::Center)
        .areas(row);
    rect
}

/// Clears a `width` by `height` popup in the middle of `area`, no taller or wider than it, draws
/// `frame_block` around it, and returns the area inside the block.
pub(crate) fn popup(
    frame: &mut Frame<'_>,
    area: Rect,
    width: u16,
    height: u16,
    frame_block: Block<'_>,
) -> Rect {
    let popup = centered_rect(width, height.min(area.height), area);
    frame.render_widget(Clear, popup);
    let inner = frame_block.inner(popup);
    frame.render_widget(frame_block, popup);
    inner
}
