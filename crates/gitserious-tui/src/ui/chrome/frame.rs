use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Block;

use crate::theme::{footer_key_style, footer_label_style, theme};

/// A key the footer offers, and what pressing it does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Hint {
    pub(crate) key: &'static str,
    pub(crate) action: &'static str,
}

impl From<(&'static str, &'static str)> for Hint {
    fn from((key, action): (&'static str, &'static str)) -> Self {
        Self { key, action }
    }
}

/// What a footer says: the page's keys on the left, the root's keys on the right.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct FooterState {
    pub(crate) page_hints: Vec<Hint>,
    pub(crate) global_hints: Vec<Hint>,
}

/// Draws the header band: a tab per label from the left, `active` marked, and the version on
/// the right. Returns where each tab landed, which is where a click selects it.
pub(crate) fn render_header<const N: usize>(
    frame: &mut Frame<'_>,
    area: Rect,
    labels: [&str; N],
    active: usize,
) -> [Rect; N] {
    let band = Style::new().fg(theme().dim).bg(theme().band);
    frame.render_widget(Block::new().style(band), area);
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
    frame.render_widget(Line::raw(version).right_aligned(), version_area);
    tabs
}

/// Keys a crowded footer drops before any other, in this order. Paging, jumps, and arrows are
/// also documented in contextual Help, jumps and paging first because the arrows reach the same
/// lines.
const SHED_FIRST: [&str; 5] = ["g/G", "b/space", "pgup/pgdn", "↑/↓", "←/→"];

/// Draws the page's hints that fit on the left and the root's hints on the right of `area`.
/// A state with no root hints, such as a confirmation that takes every key, gives the page the
/// whole row.
pub(crate) fn render_footer(frame: &mut Frame<'_>, area: Rect, state: &FooterState) {
    frame.buffer_mut().set_style(area, footer_label_style());
    let page_area = if state.global_hints.is_empty() {
        area
    } else {
        let global = hints_line(&state.global_hints);
        let global_width = u16::try_from(global.width()).unwrap_or(u16::MAX);
        let [page_area, global_area] =
            Layout::horizontal([Constraint::Fill(1), Constraint::Length(global_width)])
                .spacing(2)
                .areas(area);
        frame.render_widget(global.right_aligned(), global_area);
        page_area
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

    fn footer(
        width: u16,
        page: Pairs,
        global: Pairs,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let mut terminal = Terminal::new(TestBackend::new(width, 1))?;
        terminal.draw(|frame| {
            let state = FooterState {
                page_hints: page.iter().copied().map(Hint::from).collect(),
                global_hints: global.iter().copied().map(Hint::from).collect(),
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
