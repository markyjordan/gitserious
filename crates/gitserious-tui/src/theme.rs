use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph};

pub(crate) const MINIMUM_WIDTH: u16 = 66;
pub(crate) const MINIMUM_HEIGHT: u16 = 18;
pub(crate) const JET_BLACK: Color = Color::Rgb(0, 0, 0);
pub(crate) const ACCENT: Color = Color::Rgb(80, 160, 255);

/// One appearance: the semantic colors every redesigned screen draws with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Theme {
    /// Content background.
    pub ground: Color,
    /// The navigation bar and footer background.
    pub band: Color,
    pub text: Color,
    pub dim: Color,
    pub rule: Color,
    /// The selected row's background.
    pub cursor: Color,
    /// Something waiting on the user, such as an uninitialized repository.
    pub pending: Color,
    pub done: Color,
    /// A problem that blocks the next step.
    pub blocks: Color,
}

pub(crate) const BONE: Theme = Theme {
    ground: Color::Rgb(0x11, 0x10, 0x0E),
    band: Color::Rgb(0x1F, 0x1D, 0x1A),
    text: Color::Rgb(0xED, 0xEB, 0xDD),
    dim: Color::Rgb(0xA3, 0x9F, 0x91),
    rule: Color::Rgb(0x47, 0x43, 0x3B),
    cursor: Color::Rgb(0xED, 0xEB, 0xDD),
    pending: Color::Rgb(0xE8, 0xA3, 0x3D),
    done: Color::Rgb(0xA9, 0xC9, 0xA0),
    blocks: Color::Rgb(0xEA, 0x8F, 0x7F),
};

/// The active appearance.
pub(crate) const fn theme() -> &'static Theme {
    &BONE
}

/// Bone modal surface with the pending accent calling attention to the question.
pub(crate) fn popup_block() -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Double)
        .border_style(Style::new().fg(theme().pending))
        .style(Style::new().fg(theme().text).bg(theme().ground))
}

pub(crate) fn popup_heading_style() -> Style {
    Style::new().fg(theme().text).add_modifier(Modifier::BOLD)
}

pub(crate) fn popup_selected_style() -> Style {
    Style::new()
        .fg(theme().ground)
        .bg(theme().cursor)
        .add_modifier(Modifier::BOLD)
}

/// Modal actions are plain text: orange keys and dim labels on the content ground.
pub(crate) fn popup_hints(hints: &[(&str, &str)]) -> Line<'static> {
    let mut spans = Vec::new();
    for (index, (key, action)) in hints.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(
            (*key).to_owned(),
            Style::new()
                .fg(theme().pending)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {action}"),
            Style::new().fg(theme().dim),
        ));
    }
    Line::from(spans)
}

/// Every match of a search in a page: dark text on the dim color.
pub(crate) fn search_match_style() -> Style {
    Style::new().fg(theme().ground).bg(theme().dim)
}

/// The match a search is on: dark bold text on the pending accent.
pub(crate) fn search_current_style() -> Style {
    Style::new()
        .fg(theme().ground)
        .bg(theme().pending)
        .add_modifier(Modifier::BOLD)
}

pub(crate) fn block_title(title: &str) -> String {
    format!(" {} ", title.trim())
}

pub(crate) fn frame_style() -> Style {
    Style::default().fg(Color::DarkGray)
}
pub(crate) fn section_heading_style() -> Style {
    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
}
pub(crate) fn navigation_style() -> Style {
    Style::default().fg(JET_BLACK).bg(ACCENT)
}
pub(crate) fn navigation_key_style() -> Style {
    navigation_style().add_modifier(Modifier::BOLD)
}

pub(crate) fn selected_style(active: bool) -> Style {
    if active {
        navigation_key_style()
    } else {
        Style::default()
            .fg(Color::White)
            .bg(Color::Rgb(40, 40, 40))
            .add_modifier(Modifier::BOLD)
    }
}

pub(crate) fn focus_frame_style(active: bool) -> Style {
    if active {
        Style::default().fg(ACCENT)
    } else {
        frame_style()
    }
}

/// Shared hint text for popup controls, without imposing colors.
pub(crate) fn command_hints(hints: &[(&str, &str)]) -> Line<'static> {
    let regular = Style::default().remove_modifier(Modifier::BOLD);
    let mut spans = Vec::with_capacity(hints.len().saturating_mul(3));
    for (index, (key, action)) in hints.iter().copied().enumerate() {
        if index > 0 {
            spans.push(Span::styled("  ", regular));
        }
        spans.push(Span::styled(
            format!("[{key}]"),
            Style::default().add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(format!(" {action}"), regular));
    }
    Line::from(spans)
}

pub(crate) fn footer_key_style() -> Style {
    Style::new()
        .fg(theme().text)
        .bg(theme().band)
        .add_modifier(Modifier::BOLD)
}

pub(crate) fn footer_label_style() -> Style {
    Style::new().fg(theme().dim).bg(theme().band)
}

pub(crate) fn footer_hints(hints: &[(&str, &str)]) -> Line<'static> {
    let mut spans = Vec::with_capacity(hints.len().saturating_mul(3));
    for (index, (key, action)) in hints.iter().copied().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(key.to_owned(), footer_key_style()));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(action.to_owned(), footer_label_style()));
    }
    Line::from(spans)
}

pub(crate) const FOOTER_HEIGHT: u16 = 1;

/// The root keys every page footer ends with.
pub(crate) const ROOT_HINTS: [(&str, &str); 3] =
    [("tab", "nav bar"), ("/", "commands"), ("q", "quit")];

/// The EDIT badge: dark bold text on the pending accent.
pub(crate) const EDIT_BADGE: Style = Style::new()
    .fg(theme().ground)
    .bg(theme().pending)
    .add_modifier(Modifier::BOLD);

pub(crate) const SELECT_BADGE: Style = Style::new()
    .fg(theme().ground)
    .bg(theme().text)
    .add_modifier(Modifier::BOLD);

const BADGE_GAP: usize = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FooterBadge {
    Select,
    Edit,
    Stage,
}

impl FooterBadge {
    const fn label(self) -> &'static str {
        match self {
            Self::Select => " SELECT ",
            Self::Edit => " EDIT ",
            Self::Stage => " STAGE ",
        }
    }

    const fn style(self) -> Style {
        match self {
            Self::Edit => EDIT_BADGE,
            Self::Select | Self::Stage => SELECT_BADGE,
        }
    }

    fn width(self) -> u16 {
        u16::try_from(Span::raw(self.label()).width() + BADGE_GAP).unwrap_or(u16::MAX)
    }
}

/// The editor keeps every contextual key visible, wrapping between hints.
pub(crate) fn edit_footer_height(
    width: u16,
    badge: FooterBadge,
    hints: &[(&str, &str)],
    root: &[(&str, &str)],
) -> u16 {
    let root_width = u16::try_from(footer_hints(root).width()).unwrap_or(u16::MAX);
    let available = width.saturating_sub(2 + badge.width() + root_width + 2);
    u16::try_from(edit_hint_rows(hints, available).len()).unwrap_or(u16::MAX)
}

fn edit_hint_rows<'a>(hints: &'a [(&str, &str)], width: u16) -> Vec<&'a [(&'a str, &'a str)]> {
    let mut rows = Vec::new();
    let mut start = 0;
    for end in 1..=hints.len() {
        if end > start + 1 && footer_hints(&hints[start..end]).width() > usize::from(width) {
            rows.push(&hints[start..end - 1]);
            start = end - 1;
        }
    }
    rows.push(&hints[start..]);
    rows
}

pub(crate) fn render_edit_footer(
    frame: &mut Frame<'_>,
    area: Rect,
    badge: FooterBadge,
    hints: &[(&str, &str)],
    root: &[(&str, &str)],
) {
    let badge_width = badge.width().min(area.width);
    frame.render_widget(
        Paragraph::new(Span::styled(badge.label(), badge.style())),
        Rect::new(area.x, area.y, badge_width, 1),
    );
    let navigation = footer_hints(root);
    let navigation_width = u16::try_from(navigation.width())
        .unwrap_or(u16::MAX)
        .min(area.width);
    frame.render_widget(
        Paragraph::new(navigation).right_aligned(),
        Rect::new(area.right() - navigation_width, area.y, navigation_width, 1),
    );
    let width = area
        .width
        .saturating_sub(badge_width + navigation_width + 2);
    for (y, hints) in (area.y..area.bottom()).zip(edit_hint_rows(hints, width)) {
        frame.render_widget(
            Paragraph::new(footer_hints(hints)),
            Rect::new(area.x + badge_width, y, width, 1),
        );
    }
}

/// Render the footer background and return its content area.
pub(crate) fn render_footer_block(frame: &mut Frame<'_>, area: Rect) -> Rect {
    let block = Block::default()
        .padding(Padding::horizontal(1))
        .style(Style::new().fg(theme().text).bg(theme().band));
    let inner = block.inner(area);
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    inner
}

pub(crate) fn render_navigation_row(frame: &mut Frame<'_>, area: Rect, hints: &[(&str, &str)]) {
    render_footer(frame, area, hints, &[]);
}

/// Contextual hints on the left and root hints on the right.
pub(crate) fn render_footer(
    frame: &mut Frame<'_>,
    area: Rect,
    left: &[(&str, &str)],
    right: &[(&str, &str)],
) {
    let right = footer_hints(right);
    let right_width = u16::try_from(right.width()).unwrap_or(u16::MAX);
    let left_width = area.width.saturating_sub(right_width.saturating_add(2));
    let mut visible = left.to_vec();
    // Keep the action hints readable on compact terminals. Paging, jump and arrow
    // controls are also documented in contextual Help and can be omitted from a
    // crowded footer, jumps and paging first because the arrows reach the same
    // lines.
    for key in ["g/G", "b/space", "pgup/pgdn", "↑/↓", "←/→"] {
        if footer_hints(&visible).width() <= usize::from(left_width) {
            break;
        }
        visible.retain(|(hint, _)| *hint != key);
    }
    while footer_hints(&visible).width() > usize::from(left_width) {
        visible.pop();
    }
    frame.render_widget(
        Paragraph::new(footer_hints(&visible)).style(footer_label_style()),
        area,
    );
    frame.render_widget(
        Paragraph::new(right)
            .style(footer_label_style())
            .right_aligned(),
        Rect::new(
            area.right().saturating_sub(right_width),
            area.y,
            right_width.min(area.width),
            area.height,
        ),
    );
}

pub(crate) fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let vertical = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .split(area);
    Layout::horizontal([Constraint::Length(width.min(area.width))])
        .flex(Flex::Center)
        .split(vertical[0])[0]
}

/// Mutes navigation while a field or dialog holds focus.
pub(crate) fn dim_region(frame: &mut Frame<'_>, area: Rect) {
    frame
        .buffer_mut()
        .set_style(area, Style::new().add_modifier(Modifier::DIM));
}

pub(crate) fn normalize_background(frame: &mut Frame<'_>, area: Rect) {
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            let cell = &mut frame.buffer_mut()[(x, y)];
            if matches!(cell.bg, Color::Reset | Color::Black) {
                cell.set_bg(JET_BLACK);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn shared_navigation_row_separates_authoring_hints_without_pipes()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut terminal = Terminal::new(TestBackend::new(100, 1))?;
        terminal.draw(|frame| {
            let area = frame.area();
            render_navigation_row(
                frame,
                area,
                &[("tab", "switch"), ("↑/↓", "move"), ("enter", "select")],
            );
        })?;
        let row = (0..100)
            .map(|x| terminal.backend().buffer()[(x, 0)].symbol())
            .collect::<String>();
        assert!(row.starts_with("tab switch  ↑/↓ move  enter select"));
        assert!(!row.contains('|'));
        Ok(())
    }

    #[test]
    fn crowded_footer_drops_arrow_hints_before_switch_and_commands()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut terminal = Terminal::new(TestBackend::new(40, 1))?;
        terminal.draw(|frame| {
            render_navigation_row(
                frame,
                frame.area(),
                &[
                    ("tab/shift+tab", "switch"),
                    ("↑/↓", "move"),
                    ("←/→", "tree"),
                    ("/", "commands"),
                ],
            )
        })?;
        let row = (0..40)
            .map(|x| terminal.backend().buffer()[(x, 0)].symbol())
            .collect::<String>();
        assert!(row.starts_with("tab/shift+tab switch  / commands"));
        Ok(())
    }

    #[test]
    fn each_footer_badge_takes_its_label_and_a_one_column_gap()
    -> Result<(), Box<dyn std::error::Error>> {
        for (badge, label, background) in [
            (FooterBadge::Select, " SELECT ", theme().text),
            (FooterBadge::Edit, " EDIT ", theme().pending),
            (FooterBadge::Stage, " STAGE ", theme().text),
        ] {
            let mut terminal = Terminal::new(TestBackend::new(60, 1))?;
            terminal.draw(|frame| {
                render_edit_footer(
                    frame,
                    frame.area(),
                    badge,
                    &[("enter", "choose")],
                    &ROOT_HINTS[..1],
                );
            })?;
            let buffer = terminal.backend().buffer();
            let row = (0..60).map(|x| buffer[(x, 0)].symbol()).collect::<String>();
            assert!(row.starts_with(&format!("{label} enter choose")), "{row}");
            let width = u16::try_from(label.len())?;
            for x in 0..width {
                assert_eq!(buffer[(x, 0)].fg, theme().ground, "{label}");
                assert_eq!(buffer[(x, 0)].bg, background, "{label}");
                assert!(buffer[(x, 0)].modifier.contains(Modifier::BOLD), "{label}");
            }
            assert_ne!(buffer[(width, 0)].bg, background, "{label} gap");
        }
        Ok(())
    }

    #[test]
    fn the_edit_badge_wraps_footer_hints_at_the_same_width_as_before() {
        let hints = [
            ("ctrl+s", "review"),
            ("ctrl+t", "type"),
            ("↑/↓", "move"),
            ("alt+a", "applies"),
            ("alt+n", "doesn't apply"),
            ("esc", "back"),
        ];
        let root = &ROOT_HINTS[..1];
        assert_eq!(edit_footer_height(100, FooterBadge::Edit, &hints, root), 2);
        assert_eq!(edit_footer_height(103, FooterBadge::Edit, &hints, root), 2);
        assert_eq!(edit_footer_height(104, FooterBadge::Edit, &hints, root), 1);
        assert_eq!(
            edit_footer_height(105, FooterBadge::Select, &hints, root),
            2
        );
        assert_eq!(
            edit_footer_height(106, FooterBadge::Select, &hints, root),
            1
        );
    }

    #[test]
    fn popup_hint_actions_override_inherited_bold_without_changing_colors()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut terminal = Terminal::new(TestBackend::new(20, 1))?;
        terminal.draw(|frame| {
            frame.render_widget(
                Paragraph::new(command_hints(&[("esc", "close")])).style(
                    Style::default()
                        .fg(Color::White)
                        .bg(JET_BLACK)
                        .add_modifier(Modifier::BOLD),
                ),
                frame.area(),
            )
        })?;
        let buffer = terminal.backend().buffer();
        assert!(buffer[(0, 0)].modifier.contains(Modifier::BOLD));
        assert!(!buffer[(6, 0)].modifier.contains(Modifier::BOLD));
        assert_eq!(buffer[(6, 0)].fg, Color::White);
        assert_eq!(buffer[(6, 0)].bg, JET_BLACK);
        Ok(())
    }
}
