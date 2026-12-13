//! Where each word of a man page goes on a terminal, which printed help and the TUI share.

use unicode_width::UnicodeWidthStr;

use crate::{Body, ManPage};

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

/// What a run of text is to the page, which a view may style.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Plain,
    Heading,
    Term,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Run {
    pub role: Role,
    pub text: String,
}

/// One row of the page, its runs from left to right; a blank row has none.
pub type Line = Vec<Run>;

/// The page as man lays it out `width` columns wide: the header, each section, and the footer,
/// with a blank row between them, leaving `MARGIN` columns empty on the right and capping prose
/// at `MEASURE`.
#[must_use]
pub fn layout(page: &ManPage, width: usize) -> Vec<Line> {
    layout_with_margin(page, width, MARGIN, Some(MEASURE))
}

/// The page laid out `width` columns wide, leaving `right_margin` columns empty on the right and
/// optionally capping body prose at `max_measure` columns.
/// Pass `0` and `None` when the caller already pads the container horizontally and wants prose to
/// fill the container width.
#[must_use]
pub fn layout_with_margin(
    page: &ManPage,
    width: usize,
    right_margin: usize,
    max_measure: Option<usize>,
) -> Vec<Line> {
    let content_width = width.saturating_sub(right_margin);
    let room = max_measure
        .map_or(content_width, |limit| content_width.min(limit))
        .saturating_sub(INDENT);
    let frame = &page.frame;
    let title = frame.title();
    let mut lines = vec![
        vec![plain(title_line(
            width,
            right_margin,
            [&title, &frame.manual, &title],
        ))],
        Line::new(),
    ];
    for (index, section) in page.sections.iter().enumerate() {
        if index > 0 {
            lines.push(Line::new());
        }
        lines.push(vec![run(Role::Heading, section.heading.clone())]);
        match &section.body {
            Body::Lines(rows) => lines.extend(rows.iter().map(|row| body(plain(row.clone())))),
            Body::Paragraphs(paragraphs) => {
                for (index, paragraph) in paragraphs.iter().enumerate() {
                    if index > 0 {
                        lines.push(Line::new());
                    }
                    lines.extend(
                        wrap(paragraph, room)
                            .into_iter()
                            .map(|row| body(plain(row))),
                    );
                }
            }
            Body::References(references) => {
                let list = references
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                lines.extend(wrap(&list, room).into_iter().map(|row| body(plain(row))));
            }
            Body::Tagged(entries) => {
                for (index, entry) in entries.iter().enumerate() {
                    if index > 0 {
                        lines.push(Line::new());
                    }
                    let mut details = wrap(&entry.detail, room.saturating_sub(TAG)).into_iter();
                    let mut first = body(run(Role::Term, entry.term.clone()));
                    if entry.term.width() < TAG
                        && let Some(detail) = details.next()
                    {
                        first.push(plain(" ".repeat(TAG - entry.term.width())));
                        first.push(plain(detail));
                    }
                    lines.push(first);
                    lines.extend(details.map(|detail| {
                        let mut line = body(plain(" ".repeat(TAG)));
                        line.push(plain(detail));
                        line
                    }));
                }
            }
        }
    }
    lines.push(Line::new());
    lines.push(vec![plain(title_line(
        width,
        right_margin,
        [&frame.source, &frame.date, &title],
    ))]);
    lines
}

fn run(role: Role, text: String) -> Run {
    Run { role, text }
}

fn plain(text: String) -> Run {
    run(Role::Plain, text)
}

/// A line of a section's body, indented under its heading.
fn body(run: Run) -> Line {
    vec![plain(" ".repeat(INDENT)), run]
}

/// A man page's header or footer: the middle part centered in the window, and the others at the
/// ends of the line, all at least a space apart, leaving `right_margin` columns empty on the right.
fn title_line(width: usize, right_margin: usize, [left, middle, right]: [&str; 3]) -> String {
    let start = (width.saturating_sub(middle.width()) / 2).max(left.width() + 1);
    let end = start + middle.width();
    let gap = width
        .saturating_sub(right_margin + right.width())
        .max(end + 1)
        - end;
    format!(
        "{left}{:pad$}{middle}{:gap$}{right}",
        "",
        "",
        pad = start - left.width()
    )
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
    use crate::{Entry, Frame, Reference, Section};

    fn frame(name: &str) -> Frame {
        Frame {
            page: Reference {
                name: name.into(),
                section: 1,
            },
            manual: "Gitserious Manual".into(),
            source: "gitserious 0.1.0".into(),
            date: "2026-12-03".into(),
        }
    }

    #[test]
    fn a_no_break_space_keeps_its_words_on_one_line_and_prints_as_a_space() {
        assert_eq!(
            wrap(
                "To stage part of a file, run git\u{a0}add\u{a0}-p first.",
                37
            ),
            ["To stage part of a file, run", "git add -p first."]
        );
        assert_eq!(wrap("run git add -p", 13), ["run git add", "-p"]);
    }

    #[test]
    fn a_page_opens_with_its_header_ends_with_its_footer_and_marks_headings_and_terms() {
        let page = ManPage {
            topic: None,
            frame: frame("gitserious"),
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
        let lines = layout(&page, 80);
        let rows: Vec<Vec<(Role, &str)>> = lines
            .iter()
            .map(|line| {
                line.iter()
                    .filter(|run| !run.text.trim().is_empty())
                    .map(|run| (run.role, run.text.as_str()))
                    .collect()
            })
            .collect();

        assert_eq!(
            rows,
            [
                vec![(
                    Role::Plain,
                    "GITSERIOUS(1)                  Gitserious Manual                 GITSERIOUS(1)"
                )],
                vec![],
                vec![(Role::Heading, "SYNOPSIS")],
                vec![(Role::Plain, "gitserious [COMMAND]")],
                vec![],
                vec![(Role::Heading, "EXIT STATUS")],
                vec![
                    (Role::Term, "0"),
                    (Role::Plain, "The page was shown or printed.")
                ],
                vec![],
                vec![(
                    Role::Plain,
                    "gitserious 0.1.0                   2026-12-03                    GITSERIOUS(1)"
                )],
            ]
        );
    }

    #[test]
    fn zero_right_margin_aligns_header_and_footer_flush_with_width() -> Result<(), &'static str> {
        let page = ManPage {
            topic: Some("init".into()),
            frame: frame("gitserious-init"),
            sections: vec![Section {
                heading: "DESCRIPTION".into(),
                body: Body::Paragraphs(vec![
                    "Structured commit messages with a clear summary and body help reviewers understand why a change was made and what it affects."
                        .into(),
                ]),
            }],
        };
        let lines = layout_with_margin(&page, 100, 0, None);
        let header: String = lines[0].iter().map(|run| run.text.as_str()).collect();
        let body: String = lines[3].iter().map(|run| run.text.as_str()).collect();
        let footer: String = lines
            .last()
            .ok_or("footer")?
            .iter()
            .map(|run| run.text.as_str())
            .collect();
        assert_eq!(header.width(), 100, "{header:?}");
        assert!(header.ends_with("GITSERIOUS-INIT(1)"), "{header:?}");
        assert!(body.width() > MEASURE && body.width() <= 100, "{body:?}");
        assert_eq!(footer.width(), 100, "{footer:?}");
        assert!(footer.ends_with("GITSERIOUS-INIT(1)"), "{footer:?}");
        Ok(())
    }

    #[test]
    fn a_term_as_wide_as_the_tag_takes_its_own_line_measured_in_columns() {
        let page = ManPage {
            topic: None,
            frame: frame("gitserious"),
            sections: vec![Section {
                heading: "FILES".into(),
                body: Body::Tagged(vec![
                    Entry {
                        term: "日本".into(),
                        detail: "Wide.".into(),
                    },
                    Entry {
                        term: "abc".into(),
                        detail: "Narrow.".into(),
                    },
                ]),
            }],
        };
        let text: Vec<String> = layout(&page, 80)
            .iter()
            .map(|line| line.iter().map(|run| run.text.as_str()).collect())
            .collect();

        assert_eq!(
            text[3..7],
            ["    日本", "        Wide.", "", "    abc Narrow."]
        );
    }

    #[test]
    fn references_read_as_one_paragraph_set_apart_by_commas() {
        let page = ManPage {
            topic: None,
            frame: frame("gitserious-help"),
            sections: vec![Section {
                heading: "SEE ALSO".into(),
                body: Body::References(
                    ["gitserious", "gitserious-init", "git-init"]
                        .map(|name| Reference {
                            name: name.into(),
                            section: 1,
                        })
                        .into(),
                ),
            }],
        };
        let text: Vec<String> = layout(&page, 40)
            .iter()
            .map(|line| line.iter().map(|run| run.text.as_str()).collect())
            .collect();

        assert_eq!(
            text[2..5],
            [
                "SEE ALSO",
                "    gitserious(1), gitserious-init(1),",
                "    git-init(1)",
            ]
        );
    }
}
