use gitserious_cli::help::{self as cli, HelpDocument, catalog};
use gitserious_tui::{HelpBody, HelpEntry, HelpFrame, HelpPage, HelpSection};

/// The CLI's Help documents as TUI pages.
pub fn help_pages() -> Vec<HelpPage> {
    catalog().into_iter().map(page).collect()
}

fn page(document: HelpDocument) -> HelpPage {
    HelpPage {
        topic: document.topic,
        frame: document.frame.map(|frame| HelpFrame {
            title: frame.title,
            manual: frame.manual,
            source: frame.source,
            date: frame.date,
        }),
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
        cli::HelpBody::Entries(entries) => {
            HelpBody::Entries(entries.into_iter().map(entry).collect())
        }
        cli::HelpBody::Tagged(entries) => {
            HelpBody::Tagged(entries.into_iter().map(entry).collect())
        }
    }
}

fn entry(entry: cli::HelpEntry) -> HelpEntry {
    HelpEntry {
        term: entry.term,
        detail: entry.detail,
    }
}
