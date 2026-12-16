use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Block;

use crate::ui::theme::{
    EDIT_BADGE, JET_BLACK, MUTED, SELECT_BADGE, footer_key_style, footer_label_style, theme,
};

/// A key the footer offers, and what pressing it does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Hint {
    pub(crate) key: &'static str,
    pub(crate) action: &'static str,
}

impl Hint {
    pub(crate) const fn new(key: &'static str, action: &'static str) -> Self {
        Self { key, action }
    }
}

/// The chip before an editor's hints, naming what the keys act on.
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
}

/// How much of a field's budget its text uses.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Count {
    pub(crate) used: usize,
    pub(crate) limit: usize,
    /// Whether the field has a problem, which shows the count in the blocking color.
    pub(crate) invalid: bool,
}

/// What a footer says: an optional chip and the page's keys on the left, the root's keys and
/// the count of the field being edited on the right.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct FooterState {
    pub(crate) chip: Option<FooterBadge>,
    pub(crate) page_hints: Vec<Hint>,
    pub(crate) global_hints: Vec<Hint>,
    pub(crate) count: Option<Count>,
}

impl FooterState {
    /// The columns this footer needs to show every hint.
    pub(crate) fn width(&self) -> usize {
        let chip = self
            .chip
            .map_or(0, |chip| Span::raw(chip.label()).width() + 2);
        let right = self.right().width();
        chip + hints_line(&self.page_hints).width() + if right > 0 { right + 2 } else { 0 }
    }

    /// The root's keys, then the count.
    fn right(&self) -> Line<'static> {
        let mut line = hints_line(&self.global_hints);
        if let Some(count) = self.count {
            if !line.spans.is_empty() {
                line.push_span(Span::raw("  "));
            }
            let color = if count.invalid {
                theme().blocks
            } else {
                theme().dim
            };
            line.push_span(Span::styled(
                format!("{}/{}", count.used, count.limit),
                Style::new().fg(color),
            ));
        }
        line
    }
}

/// Lays a page out inside a margin of one column and one row: the header, dimmed while a
/// popup holds the keyboard, the body `render_body` draws, and the footer it returns, one
/// blank row apart. Returns where each tab landed, which is where a click selects it.
pub(crate) fn draw<const N: usize>(
    frame: &mut Frame<'_>,
    labels: [&str; N],
    active: usize,
    dim_header: bool,
    render_body: impl FnOnce(&mut Frame<'_>, Rect) -> FooterState,
) -> [Rect; N] {
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .spacing(1)
    .areas(frame.area().inner(Margin::new(1, 1)));
    let tabs = render_header(frame, header, labels, active);
    if dim_header {
        frame.buffer_mut().set_style(header, MUTED);
    }
    frame.render_widget(Block::new().style(Style::new().bg(theme().band)), body);
    let state = render_body(frame, body);
    render_footer(frame, footer, &state);
    tabs
}

/// Paints every cell of `area` left on the terminal's default or black background jet black,
/// so the page looks the same on any terminal.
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

/// Draws a tab per label from the left, `active` marked, and the version on the right. Returns
/// where each tab landed.
pub(crate) fn render_header<const N: usize>(
    frame: &mut Frame<'_>,
    area: Rect,
    labels: [&str; N],
    active: usize,
) -> [Rect; N] {
    let version = concat!("gitserious ", env!("CARGO_PKG_VERSION"));
    let version_width = u16::try_from(Span::raw(version).width()).unwrap_or(u16::MAX);
    let [nav_area, version_area] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(version_width)])
            .spacing(2)
            .areas(area);
    let tabs: [Rect; N] = Layout::horizontal(labels.map(|label| {
        Constraint::Length(u16::try_from(Span::raw(label).width()).unwrap_or(u16::MAX))
    }))
    .spacing(2)
    .flex(Flex::Start)
    .areas(nav_area);
    for (index, (label, tab)) in labels.into_iter().zip(tabs).enumerate() {
        let style = if index == active {
            Style::new()
                .fg(theme().text)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            Style::new().fg(theme().dim)
        };
        frame.render_widget(Line::styled(label, style), tab);
    }
    frame.render_widget(
        Line::styled(version, Style::new().fg(theme().dim)).right_aligned(),
        version_area,
    );
    tabs
}

/// The root keys every page footer ends with.
pub(crate) const ROOT_HINTS: [Hint; 3] = [
    Hint::new("tab", "nav bar"),
    Hint::new("/", "commands"),
    Hint::new("q", "quit"),
];

/// Keys a crowded footer drops before any other, in this order. Paging, jumps, and arrows are
/// also documented in contextual Help, jumps and paging first because the arrows reach the same
/// lines.
const SHED_FIRST: [&str; 5] = ["g/G", "b/space", "pgup/pgdn", "↑/↓", "←/→"];

/// Draws the chip and the page's hints that fit on the left, and the root's hints and the
/// count on the right of `area`, in one row. A state with neither, such as a confirmation that
/// takes every key, gives the page the whole row.
pub(crate) fn render_footer(frame: &mut Frame<'_>, area: Rect, state: &FooterState) {
    frame.buffer_mut().set_style(area, footer_label_style());
    let right = state.right();
    let page_area = if right.spans.is_empty() {
        area
    } else {
        let right_width = u16::try_from(right.width()).unwrap_or(u16::MAX);
        let [page_area, right_area] =
            Layout::horizontal([Constraint::Fill(1), Constraint::Length(right_width)])
                .spacing(2)
                .areas(area);
        frame.render_widget(right.right_aligned(), right_area);
        page_area
    };
    let page_area = match state.chip {
        Some(chip) => {
            let chip_width = u16::try_from(Span::raw(chip.label()).width()).unwrap_or(u16::MAX);
            let [chip_area, hints_area] =
                Layout::horizontal([Constraint::Length(chip_width), Constraint::Fill(1)])
                    .spacing(2)
                    .areas(page_area);
            frame.render_widget(Line::styled(chip.label(), chip.style()), chip_area);
            hints_area
        }
        None => page_area,
    };
    frame.render_widget(
        hints_line(&fitting(&state.page_hints, page_area.width)),
        page_area,
    );
}

/// The hints that fit in `width` columns, in their order.
fn fitting(hints: &[Hint], width: u16) -> Vec<Hint> {
    let fits = |hints: &[Hint]| hints_line(hints).width() <= usize::from(width);
    let mut visible = hints.to_vec();
    for key in SHED_FIRST {
        if fits(&visible) {
            break;
        }
        visible.retain(|hint| hint.key != key);
    }
    while !fits(&visible) {
        visible.pop();
    }
    visible
}

/// Each hint's bold key and dim action, two spaces apart.
pub(crate) fn hints_line(hints: &[Hint]) -> Line<'static> {
    let mut spans = Vec::with_capacity(hints.len().saturating_mul(4));
    for (index, hint) in hints.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(hint.key, footer_key_style()));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(hint.action, footer_label_style()));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    type Pairs<'a> = &'a [(&'static str, &'static str)];

    fn hints(pairs: Pairs) -> Vec<Hint> {
        pairs
            .iter()
            .map(|&(key, action)| Hint::new(key, action))
            .collect()
    }

    fn footer(
        width: u16,
        page: Pairs,
        global: Pairs,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let mut terminal = Terminal::new(TestBackend::new(width, 1))?;
        terminal.draw(|frame| {
            let state = FooterState {
                page_hints: hints(page),
                global_hints: hints(global),
                ..FooterState::default()
            };
            render_footer(frame, frame.area(), &state);
        })?;
        Ok((0..width)
            .map(|x| terminal.backend().buffer()[(x, 0)].symbol())
            .collect())
    }

    #[test]
    fn tabs_keep_their_widths_from_the_left_at_any_width() -> Result<(), Box<dyn std::error::Error>>
    {
        for width in [66, 140] {
            let mut terminal = Terminal::new(TestBackend::new(width, 1))?;
            let mut tabs = [Rect::default(); 4];
            terminal.draw(|frame| {
                tabs = render_header(frame, frame.area(), ["Home", "Commit", "Config", "Help"], 2);
            })?;
            assert_eq!(
                tabs.map(|tab| (tab.x, tab.width)),
                [(0, 4), (6, 6), (14, 6), (22, 4)],
                "{width}"
            );
            let buffer = terminal.backend().buffer();
            let row: String = (0..width).map(|x| buffer[(x, 0)].symbol()).collect();
            assert!(row.starts_with("Home  Commit  Config  Help "), "{row}");
            assert!(
                row.ends_with(concat!("  gitserious ", env!("CARGO_PKG_VERSION"))),
                "{row}"
            );
            assert!(buffer[(14, 0)].modifier.contains(Modifier::UNDERLINED));
            assert!(!buffer[(6, 0)].modifier.contains(Modifier::UNDERLINED));
        }
        Ok(())
    }

    #[test]
    fn hints_sit_two_spaces_apart_without_pipes() -> Result<(), Box<dyn std::error::Error>> {
        let row = footer(
            100,
            &[("tab", "switch"), ("↑/↓", "move"), ("enter", "select")],
            &[],
        )?;
        assert!(row.starts_with("tab switch  ↑/↓ move  enter select"));
        assert!(!row.contains('|'));
        Ok(())
    }

    #[test]
    fn a_crowded_footer_drops_arrow_hints_before_switch_and_commands()
    -> Result<(), Box<dyn std::error::Error>> {
        let row = footer(
            40,
            &[
                ("tab/shift+tab", "switch"),
                ("↑/↓", "move"),
                ("←/→", "tree"),
                ("/", "commands"),
            ],
            &[],
        )?;
        assert!(row.starts_with("tab/shift+tab switch  / commands"));
        Ok(())
    }

    #[test]
    fn each_chip_sits_two_columns_before_the_hints_that_fit_after_it()
    -> Result<(), Box<dyn std::error::Error>> {
        for (chip, label, background) in [
            (FooterBadge::Select, " SELECT ", theme().text),
            (FooterBadge::Edit, " EDIT ", theme().pending),
            (FooterBadge::Stage, " STAGE ", theme().text),
        ] {
            let width = u16::try_from(label.len())?;
            let mut terminal = Terminal::new(TestBackend::new(width + 30, 1))?;
            terminal.draw(|frame| {
                let state = FooterState {
                    chip: Some(chip),
                    page_hints: hints(&[("enter", "choose"), ("esc", "back")]),
                    global_hints: hints(&[("tab", "nav bar")]),
                    count: None,
                };
                render_footer(frame, frame.area(), &state);
            })?;
            let buffer = terminal.backend().buffer();
            let row: String = (0..width + 30).map(|x| buffer[(x, 0)].symbol()).collect();
            assert_eq!(row, format!("{label}  enter choose     tab nav bar"));
            for x in 0..width {
                assert_eq!(buffer[(x, 0)].fg, theme().ground, "{label}");
                assert_eq!(buffer[(x, 0)].bg, background, "{label}");
                assert!(buffer[(x, 0)].modifier.contains(Modifier::BOLD), "{label}");
            }
            for x in width..width + 2 {
                assert_ne!(buffer[(x, 0)].bg, background, "{label} gap");
            }
        }
        Ok(())
    }

    #[test]
    fn hints_fit_by_their_columns_not_their_bytes() -> Result<(), Box<dyn std::error::Error>> {
        let hints = [("↑/↓", "move"), ("enter", "select")];
        assert_eq!(footer(22, &hints, &[])?, "↑/↓ move  enter select");
        assert_eq!(footer(21, &hints, &[])?.trim_end(), "enter select");
        Ok(())
    }

    #[test]
    fn the_root_hints_keep_two_columns_from_the_page_hints()
    -> Result<(), Box<dyn std::error::Error>> {
        let page = [("y", "discard"), ("n", "keep")];
        assert_eq!(
            footer(25, &page, &[("q", "quit")])?,
            "y discard  n keep  q quit"
        );
        assert_eq!(
            footer(24, &page, &[("q", "quit")])?,
            "y discard         q quit"
        );
        Ok(())
    }

    #[test]
    fn a_footer_without_root_hints_gives_the_page_the_whole_row()
    -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            footer(17, &[("y", "discard"), ("n", "keep")], &[])?,
            "y discard  n keep"
        );
        Ok(())
    }
}
