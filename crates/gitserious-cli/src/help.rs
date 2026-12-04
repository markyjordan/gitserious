//! Help as plain data: every word, heading, and section order of each page, read from clap.

use clap::{Arg, Command};

use crate::cli::root;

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

/// The manual every page belongs to, which each header names.
const MANUAL: &str = "Gitserious Manual";

/// When the Overview last changed, which its footer shows.
const DATE: &str = "2026-12-03";

/// What gitserious is for and how it starts, which clap has no field for.
const DESCRIPTION: [&str; 3] = [
    "gitserious is a git extension for recording why a change was made. Its commit command \
     prompts for a structured message covering the intent of the change and the context behind \
     it, then stores the result in the commit itself.",
    "The fields a message asks for come from a taxonomy. Each project chooses its taxonomies in \
     gitserious.toml at the root of the repository, so every commit in the project follows the \
     same conventions. Taxonomies you define yourself are kept in your Library and are \
     available to all your projects. See gitserious-config(1).",
    "Run with no command in a terminal, gitserious opens its interactive interface. When \
     standard input or output is not a terminal, it prints the concise help instead.",
];

const EXIT_STATUS: [(&str, &str); 3] = [
    (
        "0",
        "Success. This includes quitting without committing and running init in a repository \
         that is already initialized.",
    ),
    (
        "1",
        "The command failed, and the reason is printed to stderr. commit and config also exit 1 \
         when run without a terminal.",
    ),
    (
        "2",
        "The command line was invalid, such as an unknown command, an unknown option or an \
         unexpected argument. The reason and a usage summary are printed to stderr.",
    ),
];

const ENVIRONMENT: [(&str, &str); 3] = [
    (
        "GITSERIOUS_NO_TUI",
        "Set to any value other than empty or 0 to keep gitserious out of its interactive \
         interface, even in a terminal.",
    ),
    (
        "XDG_CONFIG_HOME",
        "The base directory for the global configuration on Unix. If it is unset, empty or \
         relative, ~/.config is used.",
    ),
    (
        "COLUMNS",
        "The width for printed help when the terminal width is unknown. Help is never wider \
         than 80 columns.",
    ),
];

const FILES: [(&str, &str); 5] = [
    (
        "gitserious.toml",
        "The project's taxonomy policy, at the root of the repository.",
    ),
    (
        ".gitserious/",
        "Local state for the project, at the root of the repository. Ignored by git.",
    ),
    (
        "$XDG_CONFIG_HOME/gitserious/config.toml",
        "Global settings and your taxonomy Library on Unix, including macOS.",
    ),
    (
        r"%APPDATA%\gitserious\config\config.toml",
        "Global settings and your taxonomy Library on Windows.",
    ),
    (
        "$GIT_DIR/gitserious/draft.toml",
        "The unsent commit message. Each worktree keeps its own.",
    ),
];

const EXAMPLES: [(&str, &str); 4] = [
    (
        "gitserious init",
        "Set up gitserious in the current repository.",
    ),
    (
        "gitserious commit",
        "Write a structured commit message for the current changes.",
    ),
    (
        "gitserious help commit",
        "Show the manual for the commit command.",
    ),
    (
        "GITSERIOUS_NO_TUI=1 gitserious help",
        "Print this page as text instead of opening it in the interface.",
    ),
];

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
    std::iter::once(overview(&mut root))
        .chain(commands.iter_mut().map(document))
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

/// The Overview, a man page for gitserious that refers to each command's page.
fn overview(root: &mut Command) -> HelpDocument {
    let mut commands: Vec<&Command> = root.get_subcommands().collect();
    commands.sort_by_key(|command| command.get_name());
    let pages: Vec<String> = commands
        .iter()
        .map(|command| format!("gitserious-{}(1)", command.get_name()))
        .collect();
    let commands = pages
        .iter()
        .zip(commands)
        .map(|(page, command)| HelpEntry {
            term: page.clone(),
            detail: format!("{}.", summary(command)),
        })
        .collect();
    let see_also = pages
        .into_iter()
        .chain(["git(1)".to_owned()])
        .collect::<Vec<_>>()
        .join(", ");
    let options = options(root)
        .into_iter()
        .map(|option| HelpEntry {
            detail: format!("{}.", option.detail),
            ..option
        })
        .collect();
    let name = root.get_name().to_owned();
    HelpDocument {
        topic: None,
        frame: Some(HelpFrame {
            title: format!("{}(1)", name.to_uppercase()),
            manual: MANUAL.to_owned(),
            source: format!("{name} {}", env!("CARGO_PKG_VERSION")),
            date: DATE.to_owned(),
        }),
        sections: sections([
            (
                "NAME",
                HelpBody::Paragraphs(vec![format!("{name} - {}", summary(root))]),
            ),
            ("SYNOPSIS", usage(root)),
            (
                "DESCRIPTION",
                HelpBody::Paragraphs(DESCRIPTION.map(str::to_owned).to_vec()),
            ),
            ("COMMANDS", HelpBody::Tagged(commands)),
            ("OPTIONS", HelpBody::Tagged(options)),
            ("EXAMPLES", tagged(&EXAMPLES)),
            ("EXIT STATUS", tagged(&EXIT_STATUS)),
            ("ENVIRONMENT", tagged(&ENVIRONMENT)),
            ("FILES", tagged(&FILES)),
            ("SEE ALSO", HelpBody::Paragraphs(vec![see_also])),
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
