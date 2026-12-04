use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use crate::theme::theme;

/// How far each section's body sits right of its heading.
const INDENT: usize = 4;

/// How far a tagged paragraph's detail sits right of its term.
const TAG: usize = 4;

/// The columns a man page leaves empty at the right of the window.
const MARGIN: usize = 2;

/// The widest a man page's text runs, narrower than its header and footer.
const MEASURE: usize = 71;

/// The space between two words that a line never breaks, as in `git\u{a0}add\u{a0}-p`.
const NO_BREAK: char = '\u{a0}';

/// One page of the Help section, a man page: the overview, or a command's documentation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HelpPage {
    /// The command the page documents; the overview documents none.
    pub topic: Option<String>,
    pub frame: HelpFrame,
    pub sections: Vec<HelpSection>,
}

/// What a man page's header and footer show.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HelpFrame {
    /// The page and its section, as `GITSERIOUS(1)`, at both ends of the header and the end of
    /// the footer.
    pub title: String,
    /// The manual's name, centered in the header.
    pub manual: String,
    /// The program and its version, which open the footer.
    pub source: String,
    /// When the page last changed, centered in the footer.
    pub date: String,
}

/// A man-page section.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HelpSection {
    pub heading: String,
    pub body: HelpBody,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HelpBody {
    /// Lines shown as they are, never wrapped.
    Lines(Vec<String>),
    /// Prose, each wrapped to the page and set apart by a blank line.
    Paragraphs(Vec<String>),
    /// Terms set apart by a blank line, each detail indented under its term. A term narrower
    /// than the indent shares its line with the detail.
    Tagged(Vec<HelpEntry>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HelpEntry {
    pub term: String,
    pub detail: String,
}

impl HelpPage {
    /// The page laid out as a man page `width` columns wide: headings and terms bold, and
    /// everything else in the text color.
    #[must_use]
    pub fn lines(&self, width: u16) -> Vec<Line<'static>> {
        let text = Style::new().fg(theme().text);
        let strong = text.add_modifier(Modifier::BOLD);
        let width = usize::from(width);
        let room = width
            .saturating_sub(MARGIN)
            .min(MEASURE)
            .saturating_sub(INDENT);
        let frame = &self.frame;
        let mut lines = vec![
            Line::from(Span::styled(
                title_line(width, [&frame.title, &frame.manual, &frame.title]),
                text,
            )),
            Line::default(),
        ];
        for (index, section) in self.sections.iter().enumerate() {
            if index > 0 {
                lines.push(Line::default());
            }
            lines.push(Line::from(Span::styled(section.heading.clone(), strong)));
            match &section.body {
                HelpBody::Lines(rows) => {
                    lines.extend(rows.iter().map(|row| body(Span::styled(row.clone(), text))));
                }
                HelpBody::Paragraphs(paragraphs) => {
                    for (index, paragraph) in paragraphs.iter().enumerate() {
                        if index > 0 {
                            lines.push(Line::default());
                        }
                        lines.extend(
                            wrap(paragraph, room)
                                .into_iter()
                                .map(|row| body(Span::styled(row, text))),
                        );
                    }
                }
                HelpBody::Tagged(entries) => {
                    for (index, entry) in entries.iter().enumerate() {
                        if index > 0 {
                            lines.push(Line::default());
                        }
                        let mut details = wrap(&entry.detail, room.saturating_sub(TAG)).into_iter();
                        let mut first = body(Span::styled(entry.term.clone(), strong));
                        if entry.term.width() < TAG
                            && let Some(detail) = details.next()
                        {
                            first.push_span(" ".repeat(TAG - entry.term.width()));
                            first.push_span(Span::styled(detail, text));
                        }
                        lines.push(first);
                        lines.extend(details.map(|detail| {
                            let mut line = body(" ".repeat(TAG).into());
                            line.push_span(Span::styled(detail, text));
                            line
                        }));
                    }
                }
            }
        }
        lines.push(Line::default());
        lines.push(Line::from(Span::styled(
            title_line(width, [&frame.source, &frame.date, &frame.title]),
            text,
        )));
        lines
    }
}

/// A man page's header or footer: the middle part centered in the window, and the others at the
/// ends of the line, all at least a space apart.
fn title_line(width: usize, [left, middle, right]: [&str; 3]) -> String {
    let start = (width.saturating_sub(middle.width()) / 2).max(left.width() + 1);
    let end = start + middle.width();
    let gap = width.saturating_sub(MARGIN + right.width()).max(end + 1) - end;
    format!(
        "{left}{:pad$}{middle}{:gap$}{right}",
        "",
        "",
        pad = start - left.width()
    )
}

/// A line of a section's body, indented under its heading.
fn body(span: Span<'static>) -> Line<'static> {
    Line::from(vec![Span::raw(" ".repeat(INDENT)), span])
}

/// `text` in lines of at most `width` columns, breaking only between words; a longer word gets
/// a line of its own. Words joined by a no-break space stay on one line, which shows a space.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text
        .split(|character: char| character.is_whitespace() && character != NO_BREAK)
        .filter(|word| !word.is_empty())
    {
        match lines.last_mut() {
            Some(line) if line.width() + 1 + word.width() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
        .into_iter()
        .map(|line| line.replace(NO_BREAK, " "))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain_data<T: Clone + std::fmt::Debug + Eq + Send + Sync + 'static>() {}

    #[test]
    fn a_page_is_plain_data_that_holds_no_closure() {
        plain_data::<HelpPage>();
    }

    #[test]
    fn a_page_opens_with_its_header_ends_with_its_footer_and_bolds_headings_and_terms() {
        let page = HelpPage {
            topic: None,
            frame: HelpFrame {
                title: "GITSERIOUS(1)".into(),
                manual: "Gitserious Manual".into(),
                source: "gitserious 0.1.0".into(),
                date: "2026-12-03".into(),
            },
            sections: vec![
                HelpSection {
                    heading: "SYNOPSIS".into(),
                    body: HelpBody::Lines(vec!["gitserious [COMMAND]".into()]),
                },
                HelpSection {
                    heading: "EXIT STATUS".into(),
                    body: HelpBody::Tagged(vec![HelpEntry {
                        term: "0".into(),
                        detail: "The page was shown or printed.".into(),
                    }]),
                },
            ],
        };
        let text = Style::new().fg(theme().text);
        let strong = text.add_modifier(Modifier::BOLD);
        let styled: Vec<Vec<(String, Style)>> = page
            .lines(80)
            .into_iter()
            .map(|line| {
                line.spans
                    .into_iter()
                    .filter(|span| !span.content.trim().is_empty())
                    .map(|span| (span.content.into_owned(), span.style))
                    .collect()
            })
            .collect();

        assert_eq!(
            styled,
            [
                vec![(
                    "GITSERIOUS(1)                  Gitserious Manual                 GITSERIOUS(1)"
                        .into(),
                    text
                )],
                vec![],
                vec![("SYNOPSIS".into(), strong)],
                vec![("gitserious [COMMAND]".into(), text)],
                vec![],
                vec![("EXIT STATUS".into(), strong)],
                vec![
                    ("0".into(), strong),
                    ("The page was shown or printed.".into(), text)
                ],
                vec![],
                vec![(
                    "gitserious 0.1.0                   2026-12-03                    GITSERIOUS(1)"
                        .into(),
                    text
                )],
            ]
        );
    }
}
