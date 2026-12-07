use gitserious_manpage::{Body, ManPage};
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

/// The page laid out as a man page `width` columns wide: headings and terms bold, and
/// everything else in the text color.
#[must_use]
pub fn page_lines(page: &ManPage, width: u16) -> Vec<Line<'static>> {
    let text = Style::new().fg(theme().text);
    let strong = text.add_modifier(Modifier::BOLD);
    let width = usize::from(width);
    let room = width
        .saturating_sub(MARGIN)
        .min(MEASURE)
        .saturating_sub(INDENT);
    let frame = &page.frame;
    let mut lines = vec![
        Line::from(Span::styled(
            title_line(width, [&frame.title, &frame.manual, &frame.title]),
            text,
        )),
        Line::default(),
    ];
    for (index, section) in page.sections.iter().enumerate() {
        if index > 0 {
            lines.push(Line::default());
        }
        lines.push(Line::from(Span::styled(section.heading.clone(), strong)));
        match &section.body {
            Body::Lines(rows) => {
                lines.extend(rows.iter().map(|row| body(Span::styled(row.clone(), text))));
            }
            Body::Paragraphs(paragraphs) => {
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
            Body::Tagged(entries) => {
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
    use gitserious_manpage::{Entry, Frame, Section};

    use super::*;

    #[test]
    fn a_page_opens_with_its_header_ends_with_its_footer_and_bolds_headings_and_terms() {
        let page = ManPage {
            topic: None,
            frame: Frame {
                title: "GITSERIOUS(1)".into(),
                manual: "Gitserious Manual".into(),
                source: "gitserious 0.1.0".into(),
                date: "2026-12-03".into(),
            },
            sections: vec![
                Section {
                    heading: "SYNOPSIS".into(),
                    body: Body::Lines(vec!["gitserious [COMMAND]".into()]),
                },
                Section {
                    heading: "EXIT STATUS".into(),
                    body: Body::Tagged(vec![Entry {
                        term: "0".into(),
                        detail: "The page was shown or printed.".into(),
                    }]),
                },
            ],
        };
        let text = Style::new().fg(theme().text);
        let strong = text.add_modifier(Modifier::BOLD);
        let styled: Vec<Vec<(String, Style)>> = page_lines(&page, 80)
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
