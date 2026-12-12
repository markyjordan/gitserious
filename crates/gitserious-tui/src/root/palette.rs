use ratatui::Frame;
use ratatui::crossterm::event::{Event, KeyCode, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph};

use super::{Action, Root, Section};
use crate::theme::{block_title, command_hints, navigation_key_style};

/// One command the palette lists: what it reads and what choosing it does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PaletteItem<A> {
    pub(crate) label: String,
    pub(crate) action: A,
}

impl<A> PaletteItem<A> {
    pub(crate) fn new(label: impl Into<String>, action: A) -> Self {
        Self {
            label: label.into(),
            action,
        }
    }

    /// The same item, running `wrap` of its action, as the root does with a page's.
    fn map<B>(self, wrap: impl FnOnce(A) -> B) -> PaletteItem<B> {
        PaletteItem {
            label: self.label,
            action: wrap(self.action),
        }
    }
}

impl Root {
    /// The palette's commands on the current page, in the order it lists them.
    pub(super) fn palette_items(&self) -> Vec<PaletteItem<Action>> {
        let mut items: Vec<_> = Section::ALL
            .into_iter()
            .map(|section| {
                PaletteItem::new(format!("Open {}", section.label()), Action::Select(section))
            })
            .collect();
        if self.section == Section::Home {
            items.extend(
                self.home
                    .palette_items()
                    .into_iter()
                    .map(|item| item.map(Action::Home)),
            );
        }
        if self.section == Section::Commit {
            items.extend(
                self.commit
                    .commands()
                    .into_iter()
                    .map(|(label, request)| PaletteItem::new(label, Action::Commit(request))),
            );
        }
        items.push(PaletteItem::new("Quit", Action::Quit));
        items
    }
}

/// The command palette's search and selection.
#[derive(Default)]
pub(super) struct Palette {
    query: String,
    selected: usize,
    list: ListState,
}

/// What the root does with the palette after an event.
pub(super) enum Step {
    Keep,
    Close,
    Run(Action),
}

impl Palette {
    /// The `items` whose labels contain the query, in their order.
    fn matching(&self, items: Vec<PaletteItem<Action>>) -> Vec<PaletteItem<Action>> {
        let query = self.query.to_lowercase();
        items
            .into_iter()
            .filter(|item| item.label.to_lowercase().contains(&query))
            .collect()
    }

    pub(super) fn event(&mut self, event: Event, items: Vec<PaletteItem<Action>>) -> Step {
        if let Event::Key(key) = event {
            let items = self.matching(items);
            match key.code {
                KeyCode::Esc => return Step::Close,
                KeyCode::Up => self.selected = self.selected.saturating_sub(1),
                KeyCode::Down => {
                    self.selected = (self.selected + 1).min(items.len().saturating_sub(1))
                }
                KeyCode::Enter => {
                    if let Some(item) = items.get(self.selected) {
                        return Step::Run(item.action.clone());
                    }
                }
                KeyCode::Backspace => {
                    self.query.pop();
                    self.selected = 0;
                }
                KeyCode::Char(character) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.query.push(character);
                    self.selected = 0;
                }
                _ => {}
            }
        } else if let Event::Paste(text) = event {
            self.query.push_str(&text);
            self.selected = 0;
        }
        Step::Keep
    }

    /// Draws the search, the matching `items`, and the palette's keys in `inner`.
    pub(super) fn render(
        &mut self,
        frame: &mut Frame<'_>,
        inner: Rect,
        items: Vec<PaletteItem<Action>>,
    ) {
        let [search, list, footer] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .areas(inner);
        frame.render_widget(
            Paragraph::new(format!("/ {}", self.query))
                .block(Block::bordered().title(block_title("Search"))),
            search,
        );
        let rows: Vec<_> = self
            .matching(items)
            .into_iter()
            .map(|item| ListItem::new(item.label))
            .collect();
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        self.list
            .select((!rows.is_empty()).then_some(self.selected));
        frame.render_stateful_widget(
            List::new(rows).highlight_style(navigation_key_style()),
            list,
            &mut self.list,
        );
        frame.render_widget(
            Paragraph::new(command_hints(&[
                ("↑/↓", "select"),
                ("enter", "run"),
                ("esc", "close"),
            ])),
            footer,
        );
    }
}
