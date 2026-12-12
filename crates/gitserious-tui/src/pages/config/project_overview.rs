use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::ui::format::paths::{home_relative, keep_end};
use crate::ui::theme::{popup_selected_style, theme};
use gitserious_app::ProjectSnapshot;

/// The project identity and its missing configuration, without framed settings panels.
pub(super) fn render_empty(
    frame: &mut Frame<'_>,
    area: Rect,
    project: &ProjectSnapshot,
    home: Option<&std::path::Path>,
) -> Rect {
    render_header(frame, area, project, home);
    frame.render_widget(
        Paragraph::new("No gitserious configuration found in this project."),
        Rect::new(area.x + 1, area.y + 3, area.width.saturating_sub(1), 1),
    );
    let button = Rect::new(area.x, area.y + 5, area.width, 1).intersection(area);
    let label = " initialize gitserious";
    let key = "enter ";
    let gap = usize::from(button.width).saturating_sub(label.len() + key.len());
    frame.render_widget(
        Paragraph::new(format!("{label}{}{key}", " ".repeat(gap))).style(popup_selected_style()),
        button,
    );
    button
}

pub(super) fn render_header(
    frame: &mut Frame<'_>,
    area: Rect,
    project: &ProjectSnapshot,
    home: Option<&std::path::Path>,
) {
    let root = project.root().as_path();
    let width = usize::from(area.width.saturating_sub(2));
    let (badge, color) = if project.configuration().is_some() {
        ("✓ gitserious.toml", theme().done)
    } else {
        ("✗ gitserious.toml", theme().blocks)
    };
    let name = root
        .file_name()
        .unwrap_or(root.as_os_str())
        .to_string_lossy();
    let name = keep_end(&name, width.saturating_sub(badge.chars().count() + 1));
    let gap = width.saturating_sub(Span::raw(&name).width() + badge.chars().count());
    let title = Line::from(vec![
        Span::styled(
            name,
            Style::new().fg(theme().text).add_modifier(Modifier::BOLD),
        ),
        Span::raw(" ".repeat(gap)),
        Span::styled(badge, Style::new().fg(color)),
    ]);
    frame.render_widget(
        Paragraph::new(title),
        Rect::new(area.x + 1, area.y, area.width.saturating_sub(2), 1),
    );
    let path = keep_end(&home_relative(root, home), width);
    frame.render_widget(
        Paragraph::new(path).style(Style::new().fg(theme().dim)),
        Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), 1),
    );
}
