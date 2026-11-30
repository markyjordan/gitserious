//! Help as plain data: every word, heading, and section order of each page, read from clap.

use clap::{Arg, Command};

use crate::cli::root;

/// How far each section's body sits right of its heading.
const INDENT: usize = 4;

/// The room between an entry's term and its detail, from the widest term in its section.
const GAP: usize = 4;

/// One Help page: the overview, or a command's documentation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HelpDocument {
    /// The command the page documents; the overview documents none.
    pub topic: Option<String>,
    pub sections: Vec<HelpSection>,
}

/// A man-page section, none of them empty.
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
    /// Terms with their details aligned in a column.
    Entries(Vec<HelpEntry>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HelpEntry {
    pub term: String,
    pub detail: String,
}

/// The overview, then each command's page alphabetically.
#[must_use]
pub fn catalog() -> Vec<HelpDocument> {
    let mut root = root();
    root.build();
    let mut commands: Vec<Command> = root.get_subcommands().cloned().collect();
    commands.sort_by(|left, right| left.get_name().cmp(right.get_name()));
    std::iter::once(document(&mut root, None))
        .chain(commands.iter_mut().map(|command| {
            let topic = command.get_name().to_owned();
            document(command, Some(topic))
        }))
        .collect()
}

/// The page that documents `topic`, or the overview for none.
pub(crate) fn documenting(topic: Option<&str>) -> HelpDocument {
    let mut catalog = catalog();
    // Clap passes only commands that exist; anything else gets the overview, which leads.
    let page = catalog
        .iter()
        .position(|document| document.topic.as_deref() == topic)
        .unwrap_or_default();
    catalog.swap_remove(page)
}

fn document(command: &mut Command, topic: Option<String>) -> HelpDocument {
    let name = topic.as_ref().map_or_else(
        || "gitserious".to_owned(),
        |topic| format!("gitserious-{topic}"),
    );
    let usage = command.render_usage().to_string();
    let usage = usage.strip_prefix("Usage: ").unwrap_or(&usage);
    let description = command
        .get_long_about()
        .map(ToString::to_string)
        .unwrap_or_default();
    let mut subcommands: Vec<&Command> = command.get_subcommands().collect();
    subcommands.sort_by_key(|command| command.get_name());
    let sections = [
        (
            "NAME",
            HelpBody::Paragraphs(vec![format!("{name} - {}", summary(command))]),
        ),
        (
            "USAGE",
            HelpBody::Lines(usage.lines().map(|line| line.trim().to_owned()).collect()),
        ),
        (
            "DESCRIPTION",
            HelpBody::Paragraphs(
                description
                    .split("\n\n")
                    .skip(1)
                    .map(str::to_owned)
                    .collect(),
            ),
        ),
        (
            "COMMANDS",
            HelpBody::Entries(
                subcommands
                    .into_iter()
                    .map(|command| HelpEntry {
                        term: command.get_name().to_owned(),
                        detail: summary(command),
                    })
                    .collect(),
            ),
        ),
        (
            "ARGUMENTS",
            entries(command.get_positionals(), ToString::to_string),
        ),
        (
            "OPTIONS",
            entries(
                command.get_arguments().filter(|arg| !arg.is_positional()),
                flags,
            ),
        ),
    ];
    HelpDocument {
        topic,
        sections: sections
            .into_iter()
            .filter(|(_, body)| !body.is_empty())
            .map(|(heading, body)| HelpSection {
                heading: heading.to_owned(),
                body,
            })
            .collect(),
    }
}

/// The command's one-line about, without the period clap keeps on an explicit one.
fn summary(command: &Command) -> String {
    let about = command
        .get_about()
        .map(ToString::to_string)
        .unwrap_or_default();
    about.trim_end_matches('.').to_owned()
}

fn entries<'a>(arguments: impl Iterator<Item = &'a Arg>, term: fn(&Arg) -> String) -> HelpBody {
    HelpBody::Entries(
        arguments
            .filter(|argument| !argument.is_hide_set())
            .map(|argument| HelpEntry {
                term: term(argument),
                detail: argument
                    .get_help()
                    .map(ToString::to_string)
                    .unwrap_or_default(),
            })
            .collect(),
    )
}

/// The flag's short and long forms, as `-h, --help`.
fn flags(argument: &Arg) -> String {
    let short = argument.get_short().map(|short| format!("-{short}"));
    let long = argument.get_long().map(|long| format!("--{long}"));
    short.into_iter().chain(long).collect::<Vec<_>>().join(", ")
}

impl HelpBody {
    fn is_empty(&self) -> bool {
        match self {
            Self::Lines(lines) | Self::Paragraphs(lines) => lines.is_empty(),
            Self::Entries(entries) => entries.is_empty(),
        }
    }
}

/// The page as `gitserious help` prints it, `width` columns wide.
#[must_use]
pub fn print(document: &HelpDocument, width: usize) -> String {
    let room = width.saturating_sub(INDENT);
    let mut text = String::new();
    for (index, section) in document.sections.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        text.push_str(&section.heading);
        text.push('\n');
        let rows: Vec<String> = match &section.body {
            HelpBody::Lines(lines) => lines.clone(),
            HelpBody::Paragraphs(paragraphs) => paragraphs
                .iter()
                .enumerate()
                .flat_map(|(index, paragraph)| {
                    let blank = (index > 0).then(String::new);
                    blank.into_iter().chain(wrap(paragraph, room))
                })
                .collect(),
            HelpBody::Entries(entries) => {
                let column = entries
                    .iter()
                    .map(|entry| entry.term.chars().count())
                    .max()
                    .unwrap_or_default()
                    + GAP;
                entries
                    .iter()
                    .flat_map(|entry| {
                        let details = wrap(&entry.detail, room.saturating_sub(column));
                        if details.is_empty() {
                            return vec![entry.term.clone()];
                        }
                        details
                            .into_iter()
                            .enumerate()
                            .map(|(index, detail)| {
                                let term = if index == 0 { entry.term.as_str() } else { "" };
                                format!("{term:column$}{detail}")
                            })
                            .collect()
                    })
                    .collect()
            }
        };
        for row in rows {
            if !row.is_empty() {
                text.push_str(&" ".repeat(INDENT));
                text.push_str(&row);
            }
            text.push('\n');
        }
    }
    text
}

/// `text` in lines of at most `width` columns, breaking only between words; a longer word gets
/// a line of its own.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_lists_the_overview_then_every_command_once_alphabetically() {
        let catalog = catalog();
        let commands: Vec<&str> = catalog
            .iter()
            .filter_map(|document| document.topic.as_deref())
            .collect();
        let mut alphabetical = commands.clone();
        alphabetical.sort_unstable();

        assert_eq!(catalog.first().map(|document| &document.topic), Some(&None));
        assert_eq!(commands, alphabetical);
        for command in root().get_subcommands() {
            let name = command.get_name();
            assert_eq!(
                commands.iter().filter(|topic| **topic == name).count(),
                1,
                "{name} has one topic"
            );
        }
        assert_eq!(catalog.len(), root().get_subcommands().count() + 1);
    }
}
