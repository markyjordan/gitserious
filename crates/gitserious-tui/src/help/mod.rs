use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Padding, Paragraph};

use crate::theme::theme;

mod page;

pub use page::{HelpBody, HelpEntry, HelpPage, HelpSection};

/// The labels of the digit keys that jump to a page, by page count.
const JUMP: [&str; 9] = ["1", "1-2", "1-3", "1-4", "1-5", "1-6", "1-7", "1-8", "1-9"];

/// The widest a page wraps, however wide the frame.
const PAGE_WIDTH: u16 = 80;

/// A cell of the page: its line from the top of the page, then its column.
type Cell = (usize, u16);

/// What the mouse holds of the page's text.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Selection {
    #[default]
    None,
    /// Pressed on a cell and not yet dragged, which selects nothing.
    Pressed(Cell),
    /// Dragged from `anchor` to `head`, which selects both and every cell between them, and
    /// `copied` since.
    Spans {
        anchor: Cell,
        head: Cell,
        copied: bool,
    },
}

impl Selection {
    /// Whether the page's `cell` is selected.
    fn contains(self, cell: Cell) -> bool {
        match self {
            Self::Spans { anchor, head, .. } => {
                (anchor.min(head)..=anchor.max(head)).contains(&cell)
            }
            Self::None | Self::Pressed(_) => false,
        }
    }
}

/// Where Help's keys go.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum HelpFocus {
    /// The sidebar: arrows and digits choose the page.
    #[default]
    Pages,
    /// The page: arrows and paging scroll it.
    Reading,
}

/// The Help section's pages, chosen page, reading position, and focus.
#[derive(Debug, Default)]
pub(crate) struct HelpView {
    pages: Vec<HelpPage>,
    page: usize,
    scroll: u16,
    focus: HelpFocus,
    /// Sidebar rows from the last render, for mouse hits.
    rows: Vec<Rect>,
    /// Content rows visible in the last render, which one page key moves.
    height: u16,
    /// The page beside the rule in the last render, for mouse hits.
    pane: Rect,
    /// Where the last render drew the page's text, and the text of each line.
    text: Rect,
    lines: Vec<String>,
    selection: Selection,
}

impl HelpView {
    /// Help on the first of `pages`, in the sidebar.
    pub(crate) fn new(pages: Vec<HelpPage>) -> Self {
        Self {
            pages,
            ..Self::default()
        }
    }

    /// Help on the page of `command`, or the overview for none, in the sidebar.
    pub(crate) fn at(pages: Vec<HelpPage>, command: Option<String>) -> Self {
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
        self.focus = HelpFocus::Pages;
    }

    fn select(&mut self, page: usize) {
        if page != self.page {
            self.page = page;
            self.scroll = 0;
            self.selection = Selection::None;
        }
    }

    pub(crate) fn key(&mut self, code: KeyCode) {
        let count = self.pages.len();
        let Some(last) = count.checked_sub(1) else {
            return;
        };
        let screen = self.height.max(1);
        match (self.focus, code) {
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
            (HelpFocus::Reading, KeyCode::Left) => self.focus = HelpFocus::Pages,
            (HelpFocus::Reading, KeyCode::Up) => self.scroll = self.scroll.saturating_sub(1),
            (HelpFocus::Reading, KeyCode::Down) => self.scroll = self.scroll.saturating_add(1),
            (HelpFocus::Reading, KeyCode::PageUp) => {
                self.scroll = self.scroll.saturating_sub(screen);
            }
            (HelpFocus::Reading, KeyCode::PageDown) => {
                self.scroll = self.scroll.saturating_add(screen);
            }
            _ => {}
        }
    }

    /// A press on the page starts a selection and reads it; one on the rail chooses a page.
    /// Dragging selects, and dragging past the top or bottom scrolls a line.
    pub(crate) fn mouse(&mut self, mouse: MouseEvent) {
        let (column, row) = (mouse.column, mouse.row);
        match (mouse.kind, self.selection) {
            (MouseEventKind::Down(MouseButton::Left), _) => {
                if self.pane.contains((column, row).into()) {
                    self.selection = Selection::Pressed(self.cell(column, row));
                    self.focus = HelpFocus::Reading;
                } else {
                    self.selection = Selection::None;
                    self.click(column, row);
                }
            }
            (
                MouseEventKind::Drag(MouseButton::Left),
                Selection::Pressed(anchor) | Selection::Spans { anchor, .. },
            ) => {
                let head = self.cell(column, row);
                self.selection = Selection::Spans {
                    anchor,
                    head,
                    copied: false,
                };
            }
            (MouseEventKind::Up(MouseButton::Left), Selection::Pressed(_)) => {
                self.selection = Selection::None;
            }
            _ => {}
        }
    }

    /// The page cell nearest `column` and `row`, after scrolling a line toward a row past the
    /// text's top or bottom.
    fn cell(&mut self, column: u16, row: u16) -> Cell {
        let text = self.text;
        let last = text.bottom().saturating_sub(1).max(text.y);
        let maximum = self.lines.len().saturating_sub(usize::from(text.height));
        if row < text.y {
            self.scroll = self.scroll.saturating_sub(1);
        } else if row > last {
            self.scroll = (self.scroll + 1).min(u16::try_from(maximum).unwrap_or(u16::MAX));
        }
        let right = text.right().saturating_sub(1).max(text.x);
        (
            usize::from(self.scroll + (row.clamp(text.y, last) - text.y)),
            column.clamp(text.x, right) - text.x,
        )
    }

    fn click(&mut self, column: u16, row: u16) {
        if let Some(page) = self
            .rows
            .iter()
            .position(|rect| rect.contains((column, row).into()))
        {
            self.select(page);
            self.focus = HelpFocus::Pages;
        }
    }

    /// The selected text, one line per page line, which marks the selection copied.
    pub(crate) fn copy(&mut self) -> Option<String> {
        let Selection::Spans {
            anchor,
            head,
            copied,
        } = &mut self.selection
        else {
            return None;
        };
        let ((first, start), (last, end)) = (*anchor.min(head), *anchor.max(head));
        *copied = true;
        let text = (first..=last).map(|line| {
            let from = if line == first { start } else { 0 };
            let to = if line == last { end } else { u16::MAX };
            let mut column = 0;
            let mut selected = String::new();
            for character in self
                .lines
                .get(line)
                .into_iter()
                .flat_map(|text| text.chars())
            {
                if (from..=to).contains(&column) {
                    selected.push(character);
                }
                let width = Span::raw(character.to_string()).width();
                column = column.saturating_add(u16::try_from(width).unwrap_or(u16::MAX));
            }
            selected
        });
        Some(text.collect::<Vec<_>>().join("\n"))
    }

    pub(crate) fn hints(&self) -> Vec<(&'static str, &'static str)> {
        let copy = match self.selection {
            Selection::Spans { copied: false, .. } => Some(("ctrl+c", "copy")),
            Selection::Spans { copied: true, .. } => Some(("ctrl+c", "copied")),
            Selection::None | Selection::Pressed(_) => None,
        };
        let mut hints: Vec<_> = match self.focus {
            HelpFocus::Pages => [("→", "read"), ("↑↓", "pages")]
                .into_iter()
                .chain(
                    self.pages
                        .len()
                        .min(JUMP.len())
                        .checked_sub(1)
                        .map(|last| (JUMP[last], "jump")),
                )
                .collect(),
            HelpFocus::Reading => vec![("↑↓", "scroll"), ("pgup/pgdn", "screen"), ("←", "pages")],
        };
        hints.extend(copy);
        hints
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
        let sidebar_width = u16::try_from(widest.unwrap_or(0) + 2).unwrap_or(u16::MAX);
        let [sidebar, rule, content] = Layout::horizontal([
            Constraint::Length(sidebar_width),
            Constraint::Length(1),
            Constraint::Min(1),
        ])
        .areas(area);

        self.rows.clear();
        for (index, (label, y)) in labels
            .into_iter()
            .zip(sidebar.y + 1..sidebar.bottom())
            .enumerate()
        {
            let row = Rect::new(sidebar.x, y, sidebar.width, 1);
            let selected = index == self.page;
            let line = match (selected, self.focus) {
                (true, HelpFocus::Pages) => Paragraph::new(format!(" {label}")).style(
                    Style::new()
                        .fg(theme().ground)
                        .bg(theme().cursor)
                        .add_modifier(Modifier::BOLD),
                ),
                (true, HelpFocus::Reading) => Paragraph::new(Line::from(vec![
                    Span::raw(" "),
                    Span::styled(
                        label,
                        text.add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                    ),
                ])),
                (false, _) => Paragraph::new(format!(" {label}")).style(dim),
            };
            frame.render_widget(line, row);
            self.rows.push(row);
        }
        frame.render_widget(Block::new().borders(Borders::LEFT).border_style(dim), rule);

        let area = Block::new()
            .padding(Padding::new(1, 1, 1, 0))
            .inner(content);
        self.height = area.height;
        self.pane = content;
        self.text = area;
        let Some(page) = self.pages.get(self.page) else {
            return;
        };
        let top = match &page.topic {
            Some(command) => Line::from(vec![
                Span::styled("gitserious help: ", dim),
                Span::styled(command.as_str(), text),
            ]),
            None => Line::styled("gitserious help", dim),
        };
        let mut lines = vec![top, Line::default()];
        lines.extend(page.lines(area.width.min(PAGE_WIDTH)));
        let maximum = lines.len().saturating_sub(usize::from(area.height));
        self.scroll = self.scroll.min(u16::try_from(maximum).unwrap_or(u16::MAX));
        self.lines = lines.iter().map(ToString::to_string).collect();
        frame.render_widget(Paragraph::new(lines).scroll((self.scroll, 0)), area);
        let buffer = frame.buffer_mut();
        for (row, y) in (usize::from(self.scroll)..).zip(area.y..area.bottom()) {
            let width = self
                .lines
                .get(row)
                .map_or(0, |line| Span::raw(line).width());
            for (column, x) in (0..).zip(area.x..area.right()) {
                if usize::from(column) < width && self.selection.contains((row, column)) {
                    buffer[(x, y)].modifier.insert(Modifier::REVERSED);
                }
            }
        }
    }
}

/// The page's name in the sidebar: its command, capitalized, or the overview.
fn title(page: &HelpPage) -> String {
    let Some(command) = &page.topic else {
        return "Overview".to_owned();
    };
    let mut characters = command.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}
