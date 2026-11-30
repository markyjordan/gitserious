use gitserious_cli::help::{self as cli, HelpDocument, catalog};
use gitserious_tui::{HelpBody, HelpEntry, HelpPage, HelpSection};

/// The CLI's Help documents as TUI pages.
pub fn help_pages() -> Vec<HelpPage> {
    catalog().into_iter().map(page).collect()
}

fn page(document: HelpDocument) -> HelpPage {
    HelpPage {
        topic: document.topic,
        sections: document
            .sections
            .into_iter()
            .map(|section| HelpSection {
                heading: section.heading,
                body: body(section.body),
            })
            .collect(),
    }
}

fn body(body: cli::HelpBody) -> HelpBody {
    match body {
        cli::HelpBody::Lines(lines) => HelpBody::Lines(lines),
        cli::HelpBody::Paragraphs(paragraphs) => HelpBody::Paragraphs(paragraphs),
        cli::HelpBody::Entries(entries) => HelpBody::Entries(
            entries
                .into_iter()
                .map(|entry| HelpEntry {
                    term: entry.term,
                    detail: entry.detail,
                })
                .collect(),
        ),
    }
}
