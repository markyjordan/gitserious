use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Flex, Layout, Rect, Size};
use ratatui::widgets::{Block, Borders, Clear};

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

/// Clears a popup of `size` in the middle of `area`, no taller or wider than it, draws
/// `frame_block` around it, and returns the area inside the block.
pub(crate) fn popup(frame: &mut Frame<'_>, area: Rect, size: Size, frame_block: Block<'_>) -> Rect {
    let popup = centered_rect(size.width, size.height.min(area.height), area);
    frame.render_widget(Clear, popup);
    let inner = frame_block.inner(popup);
    frame.render_widget(frame_block, popup);
    inner
}

/// Splits `area` into a primary pane, a one-cell divider rule, and a secondary pane,
/// side by side when `side_by_side` is true and stacked otherwise.
pub(crate) fn split_panes(
    area: Rect,
    side_by_side: bool,
    primary: Constraint,
    secondary: Constraint,
) -> (Direction, [Rect; 3]) {
    let direction = if side_by_side {
        Direction::Horizontal
    } else {
        Direction::Vertical
    };
    let panes = Layout::new(direction, [primary, Constraint::Length(1), secondary]).areas(area);
    (direction, panes)
}

/// The border side that draws a one-cell divider for `direction`.
pub(crate) const fn divider_border(direction: Direction) -> Borders {
    match direction {
        Direction::Horizontal => Borders::LEFT,
        Direction::Vertical => Borders::TOP,
    }
}
