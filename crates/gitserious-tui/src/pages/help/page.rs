use gitserious_manpage::{ManPage, Role, layout_with_margin};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::ui::theme::theme;

/// The page laid out as a man page `width` columns wide: headings and terms bold, and
/// everything else in the text color.
pub(super) fn page_lines(page: &ManPage, width: u16) -> Vec<Line<'static>> {
    let text = Style::new().fg(theme().text);
    let strong = text.add_modifier(Modifier::BOLD);
    layout_with_margin(page, usize::from(width), 0, None)
        .into_iter()
        .map(|line| {
            Line::from(
                line.into_iter()
                    .map(|run| match run.role {
                        Role::Plain => Span::styled(run.text, text),
                        Role::Heading | Role::Term => Span::styled(run.text, strong),
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use gitserious_manpage::{Body, Entry, Frame, Reference, Section};

    use super::*;

    #[test]
    fn a_page_draws_its_layout_with_headings_and_terms_bold() {
        let page = ManPage {
            topic: None,
            frame: Frame {
                page: Reference {
                    name: "gitserious".into(),
                    section: 1,
                },
                manual: "Gitserious Manual".into(),
                source: "gitserious 0.1.0".into(),
                date: "2026-12-03".into(),
            },
            sections: vec![Section {
                heading: "EXIT STATUS".into(),
                body: Body::Tagged(vec![Entry {
                    term: "0".into(),
                    detail: "The page was shown or printed, and the reader quit.".into(),
                }]),
            }],
        };
        let text = Style::new().fg(theme().text);
        let strong = text.add_modifier(Modifier::BOLD);
        let drawn = page_lines(&page, 40);
        let laid_out: Vec<String> = layout_with_margin(&page, 40, 0, None)
            .iter()
            .map(|line| line.iter().map(|run| run.text.as_str()).collect())
            .collect();
        let styled: Vec<(String, Style)> = drawn
            .iter()
            .flat_map(|line| &line.spans)
            .filter(|span| !span.content.trim().is_empty())
            .map(|span| (span.content.to_string(), span.style))
            .collect();

        assert_eq!(
            drawn.iter().map(ToString::to_string).collect::<Vec<_>>(),
            laid_out
        );
        assert_eq!(
            styled[1..5],
            [
                ("EXIT STATUS".into(), strong),
                ("0".into(), strong),
                ("The page was shown or printed,".into(), text),
                ("and the reader quit.".into(), text),
            ]
        );
    }
}
