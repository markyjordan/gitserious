//! Help as plain data: every word, heading, and section order of each page, read from clap.

use clap::{Arg, Command};

use crate::cli::root;
use manuals::Manual;

mod manuals;

/// How far each section's body sits right of its heading.
const INDENT: usize = 4;

/// The room between an entry's term and its detail, from the widest term in its section.
const GAP: usize = 4;

/// How far a tagged paragraph's detail sits right of its term.
const TAG: usize = 4;

/// The columns a man page leaves empty at the right of the window.
const MARGIN: usize = 2;

/// The widest a man page's text runs, narrower than its header and footer.
const MEASURE: usize = 71;

/// The space between two words that a line never breaks, as in `git\u{a0}add\u{a0}-p`.
const NO_BREAK: char = '\u{a0}';

/// The manual every page belongs to, which each header names.
const MANUAL: &str = "Gitserious Manual";

/// When the Overview last changed, which its footer shows.
const DATE: &str = "2026-12-03";

/// One Help page: the overview, or a command's documentation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HelpDocument {
    /// The command the page documents; the overview documents none.
    pub topic: Option<String>,
    /// The header and footer of a page laid out as a man page.
    pub frame: Option<HelpFrame>,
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
    /// Terms set apart by a blank line, each detail indented under its term. A term narrower
    /// than the indent shares its line with the detail.
    Tagged(Vec<HelpEntry>),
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
    std::iter::once(page(&mut root, None))
        .chain(commands.iter_mut().map(|command| {
            let topic = command.get_name().to_owned();
            page(command, Some(topic))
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

/// The page that documents `topic`, or the overview for none: a man page once its manual is
/// written.
fn page(command: &mut Command, topic: Option<String>) -> HelpDocument {
    let name = topic.as_ref().map_or_else(
        || "gitserious".to_owned(),
        |topic| format!("gitserious-{topic}"),
    );
    match manuals::manual(&name) {
        Some(manual) => man_page(command, topic, &name, manual),
        None => document(command),
    }
}

/// A man page named `name`: its NAME, SYNOPSIS, COMMANDS, and OPTIONS from clap, and the rest
/// from its manual. COMMANDS and SEE ALSO refer to each subcommand's page.
fn man_page(
    command: &mut Command,
    topic: Option<String>,
    name: &str,
    manual: &Manual,
) -> HelpDocument {
    let mut subcommands: Vec<&Command> = command.get_subcommands().collect();
    subcommands.sort_by_key(|command| command.get_name());
    let pages: Vec<String> = subcommands
        .iter()
        .map(|command| format!("{name}-{}(1)", command.get_name()))
        .collect();
    let commands = pages
        .iter()
        .zip(subcommands)
        .map(|(page, command)| HelpEntry {
            term: page.clone(),
            detail: format!("{}.", summary(command)),
        })
        .collect();
    let see_also: Vec<String> = pages
        .into_iter()
        .chain(manual.see_also.iter().map(|page| (*page).to_owned()))
        .collect();
    let options = command
        .get_positionals()
        .filter(|argument| !argument.is_hide_set())
        .map(operand)
        .chain(options(command))
        .map(|option| HelpEntry {
            detail: format!("{}.", option.detail),
            ..option
        })
        .collect();
    HelpDocument {
        topic,
        frame: Some(HelpFrame {
            title: format!("{}(1)", name.to_uppercase()),
            manual: MANUAL.to_owned(),
            source: format!("gitserious {}", env!("CARGO_PKG_VERSION")),
            date: DATE.to_owned(),
        }),
        sections: sections([
            (
                "NAME",
                HelpBody::Paragraphs(vec![format!("{name} - {}", summary(command))]),
            ),
            ("SYNOPSIS", usage(command)),
            (
                "DESCRIPTION",
                HelpBody::Paragraphs(
                    manual
                        .description
                        .iter()
                        .map(|paragraph| (*paragraph).to_owned())
                        .collect(),
                ),
            ),
            ("COMMANDS", HelpBody::Tagged(commands)),
            ("OPTIONS", HelpBody::Tagged(options)),
            ("EXAMPLES", tagged(manual.examples)),
            ("EXIT STATUS", tagged(manual.exit_status)),
            ("ENVIRONMENT", tagged(manual.environment)),
            ("FILES", tagged(manual.files)),
            (
                "SEE ALSO",
                HelpBody::Paragraphs(
                    (!see_also.is_empty())
                        .then(|| see_also.join(", "))
                        .into_iter()
                        .collect(),
                ),
            ),
        ]),
    }
}

/// A command's page, named for the command.
fn document(command: &mut Command) -> HelpDocument {
    let topic = command.get_name().to_owned();
    let description = command
        .get_long_about()
        .map(ToString::to_string)
        .unwrap_or_default();
    HelpDocument {
        sections: sections([
            (
                "NAME",
                HelpBody::Paragraphs(vec![format!("gitserious-{topic} - {}", summary(command))]),
            ),
            ("USAGE", usage(command)),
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
                "ARGUMENTS",
                HelpBody::Entries(entries(command.get_positionals(), ToString::to_string)),
            ),
            ("OPTIONS", HelpBody::Entries(options(command))),
        ]),
        topic: Some(topic),
        frame: None,
    }
}

/// The sections that have something to show, in order.
fn sections<const N: usize>(sections: [(&str, HelpBody); N]) -> Vec<HelpSection> {
    sections
        .into_iter()
        .filter(|(_, body)| !body.is_empty())
        .map(|(heading, body)| HelpSection {
            heading: heading.to_owned(),
            body,
        })
        .collect()
}

fn tagged(entries: &[(&str, &str)]) -> HelpBody {
    HelpBody::Tagged(
        entries
            .iter()
            .map(|(term, detail)| HelpEntry {
                term: (*term).to_owned(),
                detail: (*detail).to_owned(),
            })
            .collect(),
    )
}

/// Clap's usage lines, without its `Usage: ` label.
fn usage(command: &mut Command) -> HelpBody {
    let usage = command.render_usage().to_string();
    let usage = usage.strip_prefix("Usage: ").unwrap_or(&usage);
    HelpBody::Lines(usage.lines().map(|line| line.trim().to_owned()).collect())
}

/// The command's one-line about, without the period clap keeps on an explicit one.
fn summary(command: &Command) -> String {
    let about = command
        .get_about()
        .map(ToString::to_string)
        .unwrap_or_default();
    about.trim_end_matches('.').to_owned()
}

/// A positional argument as a man page names it, as `COMMAND`, with the values it takes after
/// its help.
fn operand(argument: &Arg) -> HelpEntry {
    let help = argument
        .get_help()
        .map(ToString::to_string)
        .unwrap_or_default();
    let mut values: Vec<String> = argument
        .get_possible_values()
        .iter()
        .map(|value| value.get_name().to_owned())
        .collect();
    values.sort();
    let detail = match values.split_last() {
        None => help,
        Some((last, [])) => format!("{help}: {last}"),
        Some((last, rest)) => format!("{help}: {} or {last}", rest.join(", ")),
    };
    HelpEntry {
        term: argument.get_id().as_str().to_uppercase(),
        detail,
    }
}

/// The flags that are not positional.
fn options(command: &Command) -> Vec<HelpEntry> {
    entries(
        command.get_arguments().filter(|arg| !arg.is_positional()),
        flags,
    )
}

fn entries<'a>(
    arguments: impl Iterator<Item = &'a Arg>,
    term: fn(&Arg) -> String,
) -> Vec<HelpEntry> {
    arguments
        .filter(|argument| !argument.is_hide_set())
        .map(|argument| HelpEntry {
            term: term(argument),
            detail: argument
                .get_help()
                .map(ToString::to_string)
                .unwrap_or_default(),
        })
        .collect()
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
            Self::Entries(entries) | Self::Tagged(entries) => entries.is_empty(),
        }
    }
}

/// The page as `gitserious help` prints it, `width` columns wide.
#[must_use]
pub fn print(document: &HelpDocument, width: usize) -> String {
    let measure = match document.frame {
        Some(_) => width.saturating_sub(MARGIN).min(MEASURE),
        None => width,
    };
    let room = measure.saturating_sub(INDENT);
    let mut text = String::new();
    if let Some(frame) = &document.frame {
        text.push_str(&title_line(
            width,
            [&frame.title, &frame.manual, &frame.title],
        ));
        text.push_str("\n\n");
    }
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
            HelpBody::Tagged(entries) => entries
                .iter()
                .enumerate()
                .flat_map(|(index, entry)| {
                    let blank = (index > 0).then(String::new);
                    let mut details = wrap(&entry.detail, room.saturating_sub(TAG)).into_iter();
                    let term = if entry.term.chars().count() < TAG {
                        let detail = details.next().unwrap_or_default();
                        format!("{:TAG$}{detail}", entry.term).trim_end().to_owned()
                    } else {
                        entry.term.clone()
                    };
                    blank
                        .into_iter()
                        .chain([term])
                        .chain(details.map(|detail| format!("{:TAG$}{detail}", "")))
                        .collect::<Vec<_>>()
                })
                .collect(),
        };
        for row in rows {
            if !row.is_empty() {
                text.push_str(&" ".repeat(INDENT));
                text.push_str(&row);
            }
            text.push('\n');
        }
    }
    if let Some(frame) = &document.frame {
        text.push('\n');
        text.push_str(&title_line(
            width,
            [&frame.source, &frame.date, &frame.title],
        ));
        text.push('\n');
    }
    text
}

/// A man page's header or footer: the middle part centered in the window, and the others at the
/// ends of the line, all at least a space apart.
fn title_line(width: usize, [left, middle, right]: [&str; 3]) -> String {
    let columns = |text: &str| text.chars().count();
    let start = (width.saturating_sub(columns(middle)) / 2).max(columns(left) + 1);
    let end = start + columns(middle);
    let gap = width.saturating_sub(MARGIN + columns(right)).max(end + 1) - end;
    format!("{left:start$}{middle}{:gap$}{right}", "")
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
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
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
