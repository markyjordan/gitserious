use std::path::Path;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::Paragraph;

use crate::ui::format::paths::{home_relative, keep_end};
use crate::ui::theme::theme;

/// The title, the file, and a blank row.
pub(super) const HEIGHT: u16 = 3;

/// Names the page and the file the Library saves to.
pub(super) fn render(frame: &mut Frame<'_>, area: Rect, path: &Path, home: Option<&Path>) {
    let [title, file] =
        Layout::vertical([Constraint::Length(1); 2]).areas(area.inner(Margin::new(1, 0)));
    let dim = Style::new().fg(theme().dim);
    frame.render_widget(
        Paragraph::new(Span::styled(
            "Commit message taxonomy library",
            Style::new().fg(theme().text).add_modifier(Modifier::BOLD),
        )),
        title,
    );
    let shown = keep_end(&home_relative(path, home), usize::from(file.width));
    frame.render_widget(Paragraph::new(Span::styled(shown, dim)), file);
}
