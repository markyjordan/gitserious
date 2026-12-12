use ratatui::layout::Rect;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Section {
    Home,
    Commit,
    Config,
    Help,
}
impl Section {
    pub(super) const ALL: [Self; 4] = [Self::Home, Self::Commit, Self::Config, Self::Help];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Config => "Config",
            Self::Commit => "Commit",
            Self::Help => "Help",
        }
    }
    pub(super) fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|section| *section == self)
            .unwrap_or(0)
    }
    pub(super) fn next(self, reverse: bool) -> Self {
        let count = Self::ALL.len();
        Self::ALL[(self.index() + if reverse { count - 1 } else { 1 }) % count]
    }
}

/// Where the header last drew each page's tab.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Tabs(pub(super) [Rect; Section::ALL.len()]);

impl Tabs {
    /// The tab drawn under `column` and `row`, if any.
    pub(super) fn at(self, column: u16, row: u16) -> Option<Section> {
        Section::ALL
            .into_iter()
            .find(|section| self.0[section.index()].contains((column, row).into()))
    }

    #[cfg(test)]
    pub(super) fn area(self, section: Section) -> Rect {
        self.0[section.index()]
    }
}
