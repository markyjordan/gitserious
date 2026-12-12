use ratatui::text::Span;

/// A cell of the text: its line from the top, then its column.
pub(super) type Cell = (usize, u16);

/// What the mouse holds of the text.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Selection {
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
    /// Whether the text's `cell` is selected.
    pub(super) fn contains(self, cell: Cell) -> bool {
        match self {
            Self::Spans { anchor, head, .. } => {
                (anchor.min(head)..=anchor.max(head)).contains(&cell)
            }
            Self::None | Self::Pressed(_) => false,
        }
    }

    /// The selected part of `lines`, one line per line, which marks the selection copied.
    pub(super) fn copy(&mut self, lines: &[String]) -> Option<String> {
        let Self::Spans {
            anchor,
            head,
            copied,
        } = self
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
            for character in lines.get(line).into_iter().flat_map(|text| text.chars()) {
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
}
