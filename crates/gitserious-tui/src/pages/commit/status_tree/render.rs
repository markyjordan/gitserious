use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{PanelHeader, RowKind, StatusTree, TreeRow};
use crate::pages::commit::author::components::selection_panel::{SelectionPanel, visible_offset};
use crate::ui::format::paths::keep_end;
use crate::ui::theme::theme;

const HEADER_GAP: usize = 2;

#[derive(Clone, Copy, Eq, PartialEq)]
enum PanelLine {
    Gap,
    Row(usize),
}

impl StatusTree {
    pub(in crate::pages::commit) fn render(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        header: Option<PanelHeader>,
    ) {
        let surface = SelectionPanel::draw(frame, area);
        let list_height = area.height.saturating_sub(panel_height(0));
        let [_, header_row, rule_row, _, list, _] =
            Layout::vertical(panel_rows(list_height).map(Constraint::Length))
                .areas(surface.content());
        if let Some(header) = header {
            frame.render_widget(
                Paragraph::new(header_line(&header, usize::from(header_row.width))),
                header_row,
            );
        }
        let rule_area = surface.row(rule_row.y);
        frame.render_widget(
            Paragraph::new("⎽".repeat(usize::from(rule_area.width)))
                .style(Style::new().fg(theme().rule)),
            rule_area,
        );
        let lines = self.lines();
        let rows = usize::from(list.height);
        let selected = lines
            .iter()
            .position(|line| *line == PanelLine::Row(self.selected))
            .unwrap_or(0);
        self.line_offset = visible_offset(
            selected,
            self.line_offset.min(lines.len().saturating_sub(rows)),
            rows,
        );
        self.drawn.clear();
        for (y, line) in (list.y..list.bottom()).zip(lines.into_iter().skip(self.line_offset)) {
            let PanelLine::Row(index) = line else {
                continue;
            };
            let mut spans = spans(&self.rows[index]);
            if index == self.selected {
                let style = surface.select(frame, y);
                spans = spans.into_iter().map(|span| span.style(style)).collect();
            }
            frame.render_widget(
                Paragraph::new(Line::from(spans)),
                Rect::new(list.x, y, list.width, 1),
            );
            self.drawn.push((index, surface.row(y)));
        }
    }

    fn lines(&self) -> Vec<PanelLine> {
        let mut lines = Vec::with_capacity(self.rows.len() + 2);
        for (index, row) in self.rows.iter().enumerate() {
            if index > 0 && matches!(row.kind, RowKind::Heading { .. }) {
                lines.push(PanelLine::Gap);
            }
            lines.push(PanelLine::Row(index));
        }
        lines
    }
}

const fn panel_rows(list_height: u16) -> [u16; 6] {
    [1, 1, 1, 1, list_height, 1]
}

fn panel_height(list_height: u16) -> u16 {
    panel_rows(list_height)
        .into_iter()
        .fold(0, u16::saturating_add)
}

fn spans(row: &TreeRow) -> Vec<Span<'static>> {
    let text = Style::new().fg(theme().text);
    let dim = Style::new().fg(theme().dim);
    let indent = "  ".repeat(row.depth);
    let (mark, mark_style, label, label_style) = match &row.kind {
        RowKind::Heading { name, count } => {
            return vec![
                Span::styled(*name, text.add_modifier(Modifier::BOLD)),
                Span::styled(format!("  {count}"), dim),
            ];
        }
        RowKind::Directory {
            key: (group, _),
            closed,
            name,
        } => (
            if *closed { '▸' } else { '▾' },
            dim,
            format!("{name}/"),
            if *group == 0 { text } else { dim },
        ),
        RowKind::File { file, status, name } if file.staged => {
            (*status, Style::new().fg(theme().done), name.clone(), text)
        }
        RowKind::File { status, name, .. } => (*status, dim, name.clone(), dim),
    };
    vec![
        Span::styled(format!("{indent}{mark}"), mark_style),
        Span::styled(format!(" {label}"), label_style),
    ]
}

fn header_line(header: &PanelHeader, width: usize) -> Line<'static> {
    const WORKTREE: &str = "worktree ";
    const BRANCH: &str = "branch ";
    let right = BRANCH.len() + Span::raw(header.branch.as_str()).width();
    let room = width.saturating_sub(right + HEADER_GAP + WORKTREE.len());
    let path = keep_end(&header.worktree, room);
    let gap = width.saturating_sub(WORKTREE.len() + Span::raw(path.as_str()).width() + right);
    let dim = Style::new().fg(theme().dim);
    let text = Style::new().fg(theme().text);
    Line::from(vec![
        Span::styled(WORKTREE, dim),
        Span::styled(path, text),
        Span::raw(" ".repeat(gap)),
        Span::styled(BRANCH, dim),
        Span::styled(header.branch.clone(), text),
    ])
}
