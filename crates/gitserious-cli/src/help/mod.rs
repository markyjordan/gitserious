//! Help as plain data: every word, heading, and section order of each page, read from clap.

use clap::{Arg, Command};
use gitserious_manpage::{Body, Entry, Frame, ManPage, Section, layout};

use crate::cli::root;

mod manuals;

/// The manual every page belongs to, which each header names.
const MANUAL: &str = "Gitserious Manual";

/// When the Overview last changed, which its footer shows.
const DATE: &str = "2026-12-04";

/// The overview, then each command's page alphabetically.
#[must_use]
pub fn catalog() -> Vec<ManPage> {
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
pub(crate) fn documenting(topic: Option<&str>) -> ManPage {
    let mut catalog = catalog();
    // Clap passes only commands that exist; anything else gets the overview, which leads.
    let page = catalog
        .iter()
        .position(|document| document.topic.as_deref() == topic)
        .unwrap_or_default();
    catalog.swap_remove(page)
}

/// The man page that documents `topic`, or the overview for none: its NAME, SYNOPSIS, COMMANDS,
/// and OPTIONS from clap, and the rest from its manual. COMMANDS and SEE ALSO refer to each
/// subcommand's page.
fn page(command: &mut Command, topic: Option<String>) -> ManPage {
    let name = topic.as_ref().map_or_else(
        || "gitserious".to_owned(),
        |topic| format!("gitserious-{topic}"),
    );
    let manual = manuals::manual(&name);
    let mut subcommands: Vec<&Command> = command.get_subcommands().collect();
    subcommands.sort_by_key(|command| command.get_name());
    let pages: Vec<String> = subcommands
        .iter()
        .map(|command| format!("{name}-{}(1)", command.get_name()))
        .collect();
    let commands = pages
        .iter()
        .zip(subcommands)
        .map(|(page, command)| Entry {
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
        .map(|option| Entry {
            detail: format!("{}.", option.detail),
            ..option
        })
        .collect();
    ManPage {
        topic,
        frame: Frame {
            title: format!("{}(1)", name.to_uppercase()),
            manual: MANUAL.to_owned(),
            source: format!("gitserious {}", env!("CARGO_PKG_VERSION")),
            date: DATE.to_owned(),
        },
        sections: sections([
            (
                "NAME",
                Body::Paragraphs(vec![format!("{name} - {}", summary(command))]),
            ),
            ("SYNOPSIS", usage(command)),
            (
                "DESCRIPTION",
                Body::Paragraphs(
                    manual
                        .description
                        .iter()
                        .map(|paragraph| (*paragraph).to_owned())
                        .collect(),
                ),
            ),
            ("COMMANDS", Body::Tagged(commands)),
            ("OPTIONS", Body::Tagged(options)),
            ("EXIT STATUS", tagged(manual.exit_status)),
            ("ENVIRONMENT", tagged(manual.environment)),
            ("FILES", tagged(manual.files)),
            ("EXAMPLES", tagged(manual.examples)),
            (
                "REPORTING BUGS",
                Body::Paragraphs(
                    manual
                        .reporting_bugs
                        .iter()
                        .map(|paragraph| (*paragraph).to_owned())
                        .collect(),
                ),
            ),
            (
                "SEE ALSO",
                Body::Paragraphs(
                    (!see_also.is_empty())
                        .then(|| see_also.join(", "))
                        .into_iter()
                        .collect(),
                ),
            ),
        ]),
    }
}

/// The sections that have something to show, in order.
fn sections<const N: usize>(sections: [(&str, Body); N]) -> Vec<Section> {
    sections
        .into_iter()
        .filter(|(_, body)| !body.is_empty())
        .map(|(heading, body)| Section {
            heading: heading.to_owned(),
            body,
        })
        .collect()
}

fn tagged(entries: &[(&str, &str)]) -> Body {
    Body::Tagged(
        entries
            .iter()
            .map(|(term, detail)| Entry {
                term: (*term).to_owned(),
                detail: (*detail).to_owned(),
            })
            .collect(),
    )
}

/// Clap's usage lines, without its `Usage: ` label.
fn usage(command: &mut Command) -> Body {
    let usage = command.render_usage().to_string();
    let usage = usage.strip_prefix("Usage: ").unwrap_or(&usage);
    Body::Lines(usage.lines().map(|line| line.trim().to_owned()).collect())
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
fn operand(argument: &Arg) -> Entry {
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
    Entry {
        term: argument.get_id().as_str().to_uppercase(),
        detail,
    }
}

/// The flags that are not positional or hidden.
fn options(command: &Command) -> Vec<Entry> {
    command
        .get_arguments()
        .filter(|argument| !argument.is_positional() && !argument.is_hide_set())
        .map(|argument| Entry {
            term: flags(argument),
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

/// The page as `gitserious help` prints it, `width` columns wide.
#[must_use]
pub fn print(page: &ManPage, width: usize) -> String {
    layout(page, width)
        .iter()
        .map(|line| {
            let mut row: String = line.iter().map(|run| run.text.as_str()).collect();
            row.push('\n');
            row
        })
        .collect()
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

    #[test]
    fn every_page_has_a_written_manual() {
        for document in catalog() {
            assert!(
                document
                    .sections
                    .iter()
                    .any(|section| section.heading == "DESCRIPTION"),
                "{:?} needs a manual in help/manuals.rs",
                document.topic
            );
        }
    }
}
