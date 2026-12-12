use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Padding, Paragraph};

use crate::shell::InputMode;
use crate::ui::chrome::frame::{FooterState, Hint, ROOT_HINTS};
use crate::ui::theme::theme;
use gitserious_manpage::ManPage;

mod page;
mod pager;

use page::page_lines;
use pager::Pager;

/// The labels of the digit keys that jump to a page, by page count.
const JUMP: [&str; 9] = ["1", "1-2", "1-3", "1-4", "1-5", "1-6", "1-7", "1-8", "1-9"];

/// The widest a page wraps, however wide the frame.
const PAGE_WIDTH: u16 = 80;

/// Columns of padding on each side of the widest sidebar label.
const SIDEBAR_PADDING: usize = 2;

/// Where Help's keys go.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum HelpFocus {
    /// The sidebar: arrows and digits choose the page.
    #[default]
    Pages,
    /// The page: arrows and paging scroll it.
    Reading,
}

/// The Help section's pages, chosen page, focus, and the pager that reads it.
#[derive(Debug, Default)]
pub(crate) struct HelpView {
    pages: Vec<ManPage>,
    page: usize,
    focus: HelpFocus,
    /// Sidebar rows from the last render, for mouse hits.
    rows: Vec<Rect>,
    pager: Pager,
}

impl HelpView {
    /// Help on the first of `pages`, in the sidebar.
    pub(crate) fn new(pages: Vec<ManPage>) -> Self {
        Self {
            pages,
            ..Self::default()
        }
    }

    /// Help on the page of `command`, or the overview for none, in the sidebar.
    pub(crate) fn at(pages: Vec<ManPage>, command: Option<String>) -> Self {
        let page = pages
            .iter()
            .position(|page| page.topic == command)
            .unwrap_or_default();
        Self {
            page,
            ..Self::new(pages)
        }
    }

    /// Arriving at Help always starts in the sidebar, on the page left last.
    pub(crate) fn enter(&mut self) {
        self.browse();
    }

    /// Focuses the sidebar, which drops a query being typed.
    fn browse(&mut self) {
        self.focus = HelpFocus::Pages;
        self.pager.stop_typing();
    }

    fn select(&mut self, page: usize) {
        if page != self.page {
            self.page = page;
            self.pager.reset();
        }
    }

    /// The root's keys come first in the sidebar. While reading, the pager keeps / to search
    /// and, once a search is open, esc to close it, and it takes every key while a query is
    /// typed.
    pub(crate) fn input_mode(&self) -> InputMode {
        match self.focus {
            HelpFocus::Pages => InputMode::Browse {
                keeps_esc: false,
                keeps_slash: false,
            },
            HelpFocus::Reading if self.pager.typing() => InputMode::Captured,
            HelpFocus::Reading => InputMode::Browse {
                keeps_esc: self.pager.searching(),
                keeps_slash: true,
            },
        }
    }

    pub(crate) fn key(&mut self, key: KeyEvent) {
        if self.focus == HelpFocus::Reading && self.pager.captures(&key) {
            return self.pager.key(key);
        }
        let count = self.pages.len();
        let Some(last) = count.checked_sub(1) else {
            return;
        };
        match (self.focus, key.code) {
            (HelpFocus::Pages, KeyCode::Up) => self.select(self.page.saturating_sub(1)),
            (HelpFocus::Pages, KeyCode::Down) => self.select((self.page + 1).min(last)),
            (HelpFocus::Pages, KeyCode::Char(digit)) => {
                if let Some(page) = digit
                    .to_digit(10)
                    .and_then(|digit| usize::try_from(digit).ok())
                    .filter(|page| (1..=count).contains(page))
                {
                    self.select(page - 1);
                }
            }
            (HelpFocus::Pages, KeyCode::Right | KeyCode::Enter) => {
                self.focus = HelpFocus::Reading;
            }
            (HelpFocus::Reading, KeyCode::Left) => self.browse(),
            (HelpFocus::Reading, _) => self.pager.key(key),
            (HelpFocus::Pages, _) => {}
        }
    }

    /// A press on the page reads it, and one on the rail chooses a page. The pager selects.
    pub(crate) fn mouse(&mut self, mouse: MouseEvent) {
        if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
            if self.pager.contains(mouse.column, mouse.row) {
                self.focus = HelpFocus::Reading;
            } else {
                self.click(mouse.column, mouse.row);
            }
        }
        self.pager.mouse(mouse);
    }

    fn click(&mut self, column: u16, row: u16) {
        if let Some(page) = self
            .rows
            .iter()
            .position(|rect| rect.contains((column, row).into()))
        {
            self.select(page);
            self.browse();
        }
    }

    /// The selected text, one line per page line, which marks the selection copied.
    pub(crate) fn copy(&mut self) -> Option<String> {
        self.pager.copy()
    }

    /// The focused pane's keys, then the root keys that still work: none while a query is
    /// typed, and all but `/` while reading, where `/` searches.
    pub(crate) fn footer_state(&self) -> FooterState {
        let mut page_hints: Vec<_> = match self.focus {
            HelpFocus::Pages => [Hint::new("→", "read"), Hint::new("↑↓", "pages")]
                .into_iter()
                .chain(
                    self.pages
                        .len()
                        .min(JUMP.len())
                        .checked_sub(1)
                        .map(|last| Hint::new(JUMP[last], "jump")),
                )
                .collect(),
            HelpFocus::Reading => self.pager.hints(Hint::new("←", "pages")),
        };
        page_hints.extend(self.pager.copy_hint());
        let global_hints = match self.focus {
            HelpFocus::Pages => ROOT_HINTS.to_vec(),
            HelpFocus::Reading if self.pager.typing() => Vec::new(),
            HelpFocus::Reading => ROOT_HINTS
                .into_iter()
                .filter(|hint| hint.key != "/")
                .collect(),
        };
        FooterState {
            page_hints,
            global_hints,
            ..FooterState::default()
        }
    }

    pub(crate) fn render(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let text = Style::new().fg(theme().text);
        let dim = Style::new().fg(theme().dim);
        let digits = self.pages.len().to_string().len();
        let labels: Vec<String> = self
            .pages
            .iter()
            .enumerate()
            .map(|(index, page)| format!("{:>digits$}  {}", index + 1, title(page)))
            .collect();
        let widest = labels.iter().map(|label| Span::raw(label).width()).max();
        let sidebar_width =
            u16::try_from(widest.unwrap_or(0) + 2 * SIDEBAR_PADDING).unwrap_or(u16::MAX);
        let [sidebar, rule, content] = Layout::horizontal([
            Constraint::Length(sidebar_width),
            Constraint::Length(1),
            Constraint::Min(1),
        ])
        .areas(area);

        let sidebar_inner = Block::new()
            .padding(Padding::new(0, 0, 1, 1))
            .inner(sidebar);
        let pad = " ".repeat(SIDEBAR_PADDING);
        self.rows.clear();
        for (index, (label, y)) in labels
            .into_iter()
            .zip(sidebar_inner.y..sidebar_inner.bottom())
            .enumerate()
        {
            let row = Rect::new(sidebar_inner.x, y, sidebar_inner.width, 1);
            let selected = index == self.page;
            let line = match (selected, self.focus) {
                (true, HelpFocus::Pages) => Paragraph::new(format!("{pad}{label}")).style(
                    Style::new()
                        .fg(theme().ground)
                        .bg(theme().cursor)
                        .add_modifier(Modifier::BOLD),
                ),
                (true, HelpFocus::Reading) => Paragraph::new(Line::from(vec![
                    Span::raw(pad.clone()),
                    Span::styled(
                        label,
                        text.add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                    ),
                ])),
                (false, _) => Paragraph::new(format!("{pad}{label}")).style(dim),
            };
            frame.render_widget(line, row);
            self.rows.push(row);
        }
        frame.render_widget(
            Block::new()
                .borders(Borders::LEFT)
                .border_style(Style::new().fg(theme().rule)),
            rule,
        );

        let page = self.pages.get(self.page);
        self.pager.render(frame, content, |width| {
            page.map(|page| page_lines(page, width.min(PAGE_WIDTH)))
                .unwrap_or_default()
        });
    }
}

/// The page's name in the sidebar: its command, capitalized, or the overview.
fn title(page: &ManPage) -> String {
    let Some(command) = &page.topic else {
        return "Overview".to_owned();
    };
    let mut characters = command.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    fn sources(directory: &Path) -> std::io::Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(directory)? {
            let path = entry?.path();
            if path.is_dir() {
                found.extend(sources(&path)?);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
        Ok(found)
    }

    /// The pager moves to `ui/components/` once a second feature reads with it, which
    /// stays a plain move only while it names nothing in Help.
    #[test]
    fn the_pager_uses_nothing_from_help() -> Result<(), Box<dyn std::error::Error>> {
        let pager = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/pages/help/pager");
        let sources = sources(&pager)?;
        assert!(sources.contains(&pager.join("mod.rs")), "{sources:?}");
        for source in sources {
            let text = std::fs::read_to_string(&source)?;
            let mut paths = vec!["crate::pages::help", "super::super"];
            if source == pager.join("mod.rs") {
                paths.push("super::");
            }
            for path in paths {
                assert!(
                    !text.contains(path),
                    "{} names `{path}`; pass the pager what it needs from Help instead",
                    source.display()
                );
            }
        }
        Ok(())
    }
}
