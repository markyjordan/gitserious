use crate::ui::theme::{popup_heading_style, popup_hints, popup_selected_style};
use std::collections::BTreeSet;

use gitserious_app::{LibraryDraft, NodeId, NodeRef};
use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Margin, Rect, Size};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

pub(super) const CHOICES: [(&str, &str); 3] =
    [("space", "toggle"), ("enter", "copy"), ("esc", "cancel")];

/// The popup the shell frames for copying `property`: a row per type it can go to, and room
/// for the title, the question, and the buttons.
pub(super) fn size(library: &LibraryDraft, property: &NodeId) -> Size {
    let rows = u16::try_from(library.copy_targets(property).len()).unwrap_or(u16::MAX);
    Size::new(58, rows.saturating_add(10))
}

/// Draws the picker in `inner`, the area inside the shell's frame.
pub(super) fn render(
    frame: &mut Frame<'_>,
    inner: Rect,
    library: &LibraryDraft,
    property: &NodeId,
    cursor: usize,
    chosen: &BTreeSet<NodeId>,
) {
    let Some(NodeRef::Property {
        commit_type,
        property: source,
        ..
    }) = library.node(property)
    else {
        return;
    };
    let targets = library.copy_targets(property);
    let [title, _, message, _, list, _, buttons] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner.inner(Margin::new(1, 1)));
    frame.render_widget(
        Paragraph::new("Copy Property")
            .centered()
            .style(popup_heading_style()),
        title,
    );
    frame.render_widget(
        Paragraph::new(format!(
            "Copy \"{}\" from {} to:",
            source.name(),
            commit_type.name()
        )),
        message,
    );
    let offset = cursor.saturating_sub(usize::from(list.height).saturating_sub(1));
    let lines = targets
        .iter()
        .enumerate()
        .skip(offset)
        .map(|(index, target)| {
            let mark = if chosen.contains(target.id()) {
                'x'
            } else {
                ' '
            };
            let line = Line::from(format!("[{mark}] {}", target.name()));
            if index == cursor {
                line.style(popup_selected_style())
            } else {
                line
            }
        })
        .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(lines), list);
    let labels = CHOICES.map(|(key, label)| format!(" {key} {label} "));
    let widths = labels
        .iter()
        .map(|label| u16::try_from(label.len()).unwrap_or(u16::MAX));
    let areas = Layout::horizontal(widths.map(Constraint::Length))
        .flex(Flex::Center)
        .spacing(1)
        .split(buttons);
    for ((key, label), area) in CHOICES.iter().zip(areas.iter()) {
        frame.render_widget(
            Paragraph::new(popup_hints(&[(key, label)])).centered(),
            *area,
        );
    }
}
