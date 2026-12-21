use gitserious_core::CommitTypeDefinition;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::components::selection_panel::{INSET, SelectionPanel, visible_offset};
use super::state::{AuthoringSession, CatalogTab};
use crate::pages::commit::truncate;
use crate::ui::theme::theme;

const PICKER_KEY_GAP: u16 = 2;
const TAB_GAP: u16 = 3;
const PADDING_ROWS: u16 = 1;
const TABS_ROWS: u16 = 1;
const RULE_ROWS: u16 = 1;

pub(super) fn render(frame: &mut Frame<'_>, area: Rect, session: &mut AuthoringSession) {
    let content_width = area.width.saturating_sub(INSET * 2);
    let key_width = picker_key_width(&session.definitions, content_width);
    let type_count = session.definitions.len();
    let room = area.height.saturating_sub(panel_height(0));
    let list_height = u16::try_from(type_count)
        .unwrap_or(u16::MAX)
        .min(room)
        .max(1);
    let panel = Rect {
        height: panel_height(list_height).min(area.height),
        ..area
    };
    let surface = SelectionPanel::draw(frame, panel);
    let [_, taxonomies, rule_row, _, list, _] =
        Layout::vertical(panel_rows(list_height).map(Constraint::Length)).areas(surface.content());
    let active_tab = render_catalog_tabs(frame, taxonomies, session);
    tab_rule(frame, surface.row(rule_row.y), active_tab);
    let rows = usize::from(list.height);
    // A taller list scrolls back up first, so it never shows blank rows below the last type.
    let offset = visible_offset(
        session.selected_type,
        session.type_offset.min(type_count.saturating_sub(rows)),
        rows,
    );
    session.type_offset = offset;
    for (y, index) in (list.y..list.bottom()).zip(offset..type_count) {
        let definition = &session.definitions[index];
        let row = surface.row(y);
        let (key_style, description_style) = if index == session.selected_type {
            let style = surface.select(frame, y);
            (style, style)
        } else {
            (Style::new().fg(theme().text), Style::new().fg(theme().dim))
        };
        let [key, rest] = Layout::horizontal([Constraint::Length(key_width), Constraint::Min(0)])
            .areas(Rect::new(list.x, y, list.width, 1));
        frame.render_widget(
            Paragraph::new(definition.id().as_str()).style(key_style),
            key,
        );
        frame.render_widget(
            Paragraph::new(truncate(definition.description(), usize::from(rest.width)))
                .style(description_style),
            rest,
        );
        session.type_rows.push((index, row));
    }
}

const fn panel_rows(list_height: u16) -> [u16; 6] {
    [
        PADDING_ROWS,
        TABS_ROWS,
        RULE_ROWS,
        PADDING_ROWS,
        list_height,
        PADDING_ROWS,
    ]
}

fn tab_rule(frame: &mut Frame<'_>, area: Rect, active_tab: Option<Rect>) {
    let base_style = Style::new().fg(theme().rule);
    let active_style = Style::new().fg(theme().text);
    let Some(tab) = active_tab else {
        frame.render_widget(
            Paragraph::new("─".repeat(usize::from(area.width))).style(base_style),
            area,
        );
        return;
    };
    let bar_start = tab.x.saturating_sub(1).max(area.x);
    let bar_end = tab.right().saturating_add(1).min(area.right());
    let left = usize::from(bar_start.saturating_sub(area.x));
    let mid = usize::from(bar_end.saturating_sub(bar_start));
    let right = usize::from(area.right().saturating_sub(bar_end));
    let line = Line::from(vec![
        Span::styled("─".repeat(left), base_style),
        Span::styled("━".repeat(mid), active_style),
        Span::styled("─".repeat(right), base_style),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

fn panel_height(list_height: u16) -> u16 {
    panel_rows(list_height)
        .into_iter()
        .fold(0, u16::saturating_add)
}

/// Taxonomy ids from the left, returning the active tab's rect for the integrated rule bar.
fn render_catalog_tabs(
    frame: &mut Frame<'_>,
    area: Rect,
    session: &mut AuthoringSession,
) -> Option<Rect> {
    let mut x = area.x;
    let mut active_tab = None;
    let mut catalogs = session.available_type_catalogs();
    let total_width: u16 = catalogs
        .iter()
        .map(|kind| label_width(&session.catalog_label(*kind)).saturating_add(TAB_GAP))
        .fold(0, u16::saturating_add);
    if total_width > area.width {
        let selected = catalogs
            .iter()
            .position(|kind| *kind == session.type_catalog)
            .unwrap_or(0);
        catalogs.rotate_left(selected);
    }
    for kind in catalogs {
        if x >= area.right() {
            break;
        }
        let active = session.type_catalog == kind;
        let label = session.catalog_label(kind);
        let width = label_width(&label).min(area.right().saturating_sub(x));
        let tab = Rect::new(x, area.y, width, 1);
        let style = if active {
            active_tab = Some(tab);
            Style::new().fg(theme().text).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme().dim)
        };
        frame.render_widget(Paragraph::new(label).style(style), tab);
        session.catalog_tabs.push(CatalogTab { kind, area: tab });
        x = x.saturating_add(width).saturating_add(TAB_GAP);
    }
    active_tab
}

fn picker_key_width(definitions: &[CommitTypeDefinition], content_width: u16) -> u16 {
    definitions
        .iter()
        .map(|definition| label_width(definition.id().as_str()))
        .max()
        .unwrap_or(1)
        .saturating_add(PICKER_KEY_GAP)
        .min(content_width / 2)
}

fn label_width(label: &str) -> u16 {
    u16::try_from(Line::from(label).width()).unwrap_or(u16::MAX)
}
