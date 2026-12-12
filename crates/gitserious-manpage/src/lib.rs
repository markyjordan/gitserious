//! A man page as plain data, which every view of gitserious's help draws.

use std::fmt;

mod layout;

pub use layout::{Line, Role, Run, layout, layout_with_margin};

/// One Help page, a man page: the overview, or a command's documentation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ManPage {
    /// The command the page documents; the overview documents none.
    pub topic: Option<String>,
    pub frame: Frame,
    pub sections: Vec<Section>,
}

/// What a man page's header and footer show.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Frame {
    /// The page itself, whose title the header shows at both ends and the footer at its end.
    pub page: Reference,
    /// The manual's name, centered in the header.
    pub manual: String,
    /// The program and its version, which open the footer.
    pub source: String,
    /// When the page last changed, centered in the footer.
    pub date: String,
}

impl Frame {
    /// The page's name in capitals and its section, as `GITSERIOUS-INIT(1)`.
    #[must_use]
    pub fn title(&self) -> String {
        format!("{}({})", self.page.name.to_uppercase(), self.page.section)
    }
}

/// A man page by its name and section, written `git-init(1)`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reference {
    pub name: String,
    pub section: u8,
}

impl fmt::Display for Reference {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}({})", self.name, self.section)
    }
}

/// A man-page section, none of them empty.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Section {
    pub heading: String,
    pub body: Body,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Body {
    /// Lines shown as they are, never wrapped.
    Lines(Vec<String>),
    /// Prose, each wrapped to the page and set apart by a blank line.
    Paragraphs(Vec<String>),
    /// Terms set apart by a blank line, each detail indented under its term. A term narrower
    /// than the indent shares its line with the detail.
    Tagged(Vec<Entry>),
    /// Other man pages, listed in one paragraph and set apart by commas.
    References(Vec<Reference>),
}

impl Body {
    /// Whether the body has nothing to show, so its section is left out.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Lines(lines) | Self::Paragraphs(lines) => lines.is_empty(),
            Self::Tagged(entries) => entries.is_empty(),
            Self::References(references) => references.is_empty(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub term: String,
    pub detail: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain_data<T: Clone + std::fmt::Debug + Eq + Send + Sync + 'static>() {}

    #[test]
    fn a_page_is_plain_data_that_holds_no_closure() {
        plain_data::<ManPage>();
    }
}
