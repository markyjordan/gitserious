use gitserious_app::RepositoryStatus;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::author::components::selection_panel::{INSET, SelectionPanel};
use super::truncate;
use crate::ui::chrome::frame::{Hint, hints_line};
use crate::ui::format::paths::keep_end;
use crate::ui::theme::theme;

const HEADER_GAP: usize = 2;

/// The top header of a Commit panel: a dim taxonomy name and commit type on the
/// left, and the branch on the right when a repository snapshot is present.
pub(crate) struct PanelTop<'a> {
    pub(crate) taxonomy: &'a str,
    pub(crate) commit_type: &'a str,
    pub(crate) branch: Option<&'a str>,
}

/// How the panel's status detail is colored and truncated.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DetailKind {
    Path,
    Notice,
    Warning,
    Blocker,
    Plain,
}

/// The right-hand side of a Commit panel's status row.
pub(crate) enum StatusAction<'a> {
    Hints(&'a [Hint]),
    Text(&'a str),
}

/// The inner regions of a full-body Commit panel.
pub(crate) struct CommitPanel {
    pub(crate) content: Rect,
    pub(crate) status: Rect,
    bottom_rule: Rect,
}

/// Fills `area` with the band. Draws the top header and its rule when `header`
/// is given (otherwise the caller draws its own top, as the status tree and
/// type picker do), and always draws the bottom rule. Returns the content and
/// status regions between them.
pub(crate) fn commit_panel(
    frame: &mut Frame<'_>,
    area: Rect,
    header: Option<PanelTop<'_>>,
) -> CommitPanel {
    let _ = SelectionPanel::draw(frame, area);
    let inner_x = area.x.saturating_add(INSET);
    let inner_width = area.width.saturating_sub(INSET.saturating_mul(2));
    let bottom_rule_y = area.bottom().saturating_sub(3);
    let status_y = area.bottom().saturating_sub(2);
    let bottom_rule = Rect::new(area.x, bottom_rule_y, area.width, 1).intersection(area);
    let status = Rect::new(inner_x, status_y, inner_width, 1).intersection(area);
    upper_rule(frame, bottom_rule);

    let content = if let Some(top) = header {
        let header_row =
            Rect::new(inner_x, area.y.saturating_add(1), inner_width, 1).intersection(area);
        let header_rule =
            Rect::new(area.x, area.y.saturating_add(2), area.width, 1).intersection(area);
        render_header(frame, header_row, &top);
        lower_rule(frame, header_rule);
        let content_y = area.y.saturating_add(4).min(bottom_rule_y);
        Rect::new(
            area.x,
            content_y,
            area.width,
            bottom_rule_y.saturating_sub(content_y),
        )
    } else {
        Rect::new(area.x, area.y, area.width, area.height.saturating_sub(3))
    };

    CommitPanel {
        content,
        status,
        bottom_rule,
    }
}

impl CommitPanel {
    /// Redraws the bottom rule above the status row.
    pub(crate) fn draw_bottom_rule(&self, frame: &mut Frame<'_>) {
        upper_rule(frame, self.bottom_rule);
    }

    /// Draws the left detail (truncated to fit) and right action (never cut) on
    /// the panel's status row.
    pub(crate) fn render_status(
        &self,
        frame: &mut Frame<'_>,
        detail: &str,
        kind: DetailKind,
        action: StatusAction<'_>,
    ) {
        if self.status.width == 0 || self.status.height == 0 {
            return;
        }
        let right_line = match action {
            StatusAction::Hints(hints) => hints_line(hints),
            StatusAction::Text(text) => Line::styled(text.to_owned(), Style::new().fg(theme().dim)),
        };
        let action_width = u16::try_from(right_line.width())
            .unwrap_or(u16::MAX)
            .min(self.status.width);
        let left_area = if action_width == 0 {
            self.status
        } else {
            let [left, right] =
                Layout::horizontal([Constraint::Fill(1), Constraint::Length(action_width)])
                    .spacing(2)
                    .areas(self.status);
            frame.render_widget(Paragraph::new(right_line).right_aligned(), right);
            left
        };
        if left_area.width == 0 {
            return;
        }
        let single_line = single_line(detail);
        let width = usize::from(left_area.width);
        let shown = match kind {
            DetailKind::Path => keep_end(&single_line, width),
            DetailKind::Notice | DetailKind::Warning | DetailKind::Blocker | DetailKind::Plain => {
                truncate(&single_line, width)
            }
        };
        let color = match kind {
            DetailKind::Blocker => theme().blocks,
            DetailKind::Notice | DetailKind::Warning => theme().pending,
            DetailKind::Path | DetailKind::Plain => theme().dim,
        };
        frame.render_widget(
            Paragraph::new(shown).style(Style::new().fg(color)),
            left_area,
        );
    }
}

/// Number of entries in `snapshot` with a staged index status.
pub(crate) fn staged_count(snapshot: Option<&RepositoryStatus>) -> usize {
    snapshot.map_or(0, |snapshot| {
        snapshot
            .entries
            .iter()
            .filter(|entry| !entry.untracked && !matches!(entry.index, '.' | ' '))
            .count()
    })
}

/// The staged count label and its style kind for authoring status rows.
pub(crate) fn staged_detail(count: usize) -> (String, DetailKind) {
    if count == 0 {
        ("nothing staged".to_owned(), DetailKind::Warning)
    } else {
        (format!("{count} staged"), DetailKind::Plain)
    }
}

fn render_header(frame: &mut Frame<'_>, area: Rect, header: &PanelTop<'_>) {
    const BRANCH: &str = "branch ";
    if area.width == 0 || area.height == 0 {
        return;
    }
    let dim = Style::new().fg(theme().dim);
    let text = Style::new().fg(theme().text);
    let prefix = format!("{} ", header.taxonomy);
    let prefix_width = Span::raw(&prefix).width();
    let width = usize::from(area.width);
    let mut spans = Vec::with_capacity(5);
    if let Some(branch) = header.branch {
        let right = BRANCH.len() + Span::raw(branch).width();
        let room = width.saturating_sub(right + HEADER_GAP + prefix_width);
        let value = truncate(header.commit_type, room);
        let gap = width.saturating_sub(prefix_width + Span::raw(value.as_str()).width() + right);
        spans.push(Span::styled(prefix, dim));
        spans.push(Span::styled(value, text));
        spans.push(Span::raw(" ".repeat(gap)));
        spans.push(Span::styled(BRANCH, dim));
        spans.push(Span::styled(branch.to_owned(), text));
    } else {
        let room = width.saturating_sub(prefix_width);
        let value = truncate(header.commit_type, room);
        spans.push(Span::styled(prefix, dim));
        spans.push(Span::styled(value, text));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn upper_rule(frame: &mut Frame<'_>, area: Rect) {
    frame.render_widget(
        Paragraph::new("▔".repeat(usize::from(area.width))).style(Style::new().fg(theme().rule)),
        area,
    );
}

pub(in crate::pages::commit) fn lower_rule(frame: &mut Frame<'_>, area: Rect) {
    frame.render_widget(
        Paragraph::new("▁".repeat(usize::from(area.width))).style(Style::new().fg(theme().rule)),
        area,
    );
}

fn single_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
