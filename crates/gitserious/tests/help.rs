/// The pages the executable gives the TUI, from the executable's own source.
#[path = "../src/help.rs"]
mod help;
mod support;

use std::error::Error;
use std::process::Output;

use gitserious_cli::help::{catalog, print};
use gitserious_tui::HelpPage;
use help::help_pages;
use ratatui::style::Modifier;
use support::Home;

const DOCUMENTED: [&str; 3] = ["init", "config", "commit"];
const COMMANDS: [Option<&str>; 5] = [
    None,
    Some("init"),
    Some("config"),
    Some("commit"),
    Some("help"),
];
const COLUMNS: usize = 80;
/// Every section a `help` page can have, in the order it has them.
const SECTIONS: [&str; 12] = [
    "NAME",
    "SYNOPSIS",
    "USAGE",
    "DESCRIPTION",
    "COMMANDS",
    "ARGUMENTS",
    "OPTIONS",
    "EXIT STATUS",
    "ENVIRONMENT",
    "FILES",
    "EXAMPLES",
    "SEE ALSO",
];

/// Every stream of the child is a pipe, so clap takes the terminal width from `COLUMNS`.
fn run(columns: usize, arguments: &[&str]) -> Result<Output, Box<dyn Error>> {
    let home = Home::new()?;
    Ok(home
        .command(home.path())
        .args(arguments)
        .env("COLUMNS", columns.to_string())
        .output()?)
}

fn succeed_at(columns: usize, arguments: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = run(columns, arguments)?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() || !stderr.is_empty() {
        return Err(format!("{arguments:?} failed: {stderr}").into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn concise() -> Result<String, Box<dyn Error>> {
    succeed_at(COLUMNS, &["-h"])
}

fn long_flag() -> Result<String, Box<dyn Error>> {
    succeed_at(COLUMNS, &["--help"])
}

fn detailed(command: Option<&str>) -> Result<String, Box<dyn Error>> {
    succeed_at(COLUMNS, &[&["help"][..], command.as_slice()].concat())
}

/// A command, `None` for the root, and one help it prints.
type Printed = (Option<&'static str>, String);

/// What `-h` and `--help` print, then what `help` prints for every command.
fn every_help() -> Result<Vec<Printed>, Box<dyn Error>> {
    let mut helps = vec![(None, concise()?), (None, long_flag()?)];
    for command in COMMANDS {
        helps.push((command, detailed(command)?));
    }
    Ok(helps)
}

/// The flags listed under the concise help's `Options:` or a page's `OPTIONS`.
fn flags(help: &str) -> Vec<String> {
    sections(help)
        .into_iter()
        .filter(|(name, _)| matches!(*name, "Options:" | "OPTIONS"))
        .flat_map(|(_, body)| body)
        .filter(|line| line.trim_start().starts_with('-'))
        .filter_map(|line| line.trim().split("  ").next())
        .map(str::to_owned)
        .collect()
}

/// A line at column 0 that ends in a colon, as clap writes them, or is in capitals, as a page
/// writes them.
fn is_heading(line: &str) -> bool {
    !line.starts_with(' ')
        && (line.ends_with(':')
            || (line.chars().any(char::is_alphabetic) && line.to_uppercase() == line))
}

/// Each heading with the lines below it, up to the next line at column 0.
fn sections(help: &str) -> Vec<(&str, Vec<&str>)> {
    let mut sections: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut open = false;
    for line in help.lines() {
        if is_heading(line) {
            sections.push((line, Vec::new()));
            open = true;
        } else if !line.is_empty() && !line.starts_with(' ') {
            open = false;
        } else if let Some((_, body)) = sections.last_mut().filter(|_| open) {
            body.push(line);
        }
    }
    sections
}

/// The usage lines below the concise help's `Usage:`, or a page's `USAGE` or `SYNOPSIS`.
fn usage(help: &str) -> Vec<String> {
    if let Some((_, rest)) = help.split_once("Usage: ") {
        let usage = rest.split("\n\n").next().unwrap_or_default();
        return usage.lines().map(|line| line.trim().to_owned()).collect();
    }
    sections(help)
        .into_iter()
        .find(|(heading, _)| matches!(*heading, "USAGE" | "SYNOPSIS"))
        .map(|(_, body)| {
            body.iter()
                .take_while(|line| !line.is_empty())
                .map(|line| line.trim().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn command_lines(help: &str) -> impl Iterator<Item = &str> {
    help.split("Commands:\n")
        .nth(1)
        .unwrap_or_default()
        .lines()
        .take_while(|line| !line.is_empty())
}

fn command_names(help: &str) -> Vec<&str> {
    command_lines(help)
        .filter_map(|line| line.split_whitespace().next())
        .collect()
}

#[test]
fn both_help_flags_print_the_concise_help_listing_the_root_options() -> Result<(), Box<dyn Error>> {
    let help = concise()?;
    let entries: Vec<_> = help.lines().map(str::trim).collect();

    assert_eq!(long_flag()?, help);
    assert_ne!(help, detailed(None)?);
    for (flag, description) in [
        ("-h, --help", "Print the concise help"),
        ("-V, --version", "Print the version"),
    ] {
        assert!(
            entries
                .iter()
                .any(|line| line.starts_with(&format!("{flag} "))
                    && line.ends_with(&format!(" {description}"))),
            "{help}"
        );
    }
    Ok(())
}

#[test]
fn root_flags_with_a_command_are_usage_errors_that_name_the_way_out() -> Result<(), Box<dyn Error>>
{
    for (command, documented) in [
        (&["init"][..], "init"),
        (&["config"], "config"),
        (&["commit"], "commit"),
        (&["help"], "help"),
        (&["help", "commit"], "commit"),
    ] {
        let help =
            format!("Use `gitserious help {documented}` for command-specific documentation.");
        for (flag, tip) in [
            ("-h", help.as_str()),
            ("--help", &help),
            (
                "-V",
                "Use `gitserious --version` without a command to print the version.",
            ),
            (
                "--version",
                "Use `gitserious --version` without a command to print the version.",
            ),
        ] {
            for arguments in [[&[flag], command].concat(), [command, &[flag]].concat()] {
                let output = run(COLUMNS, &arguments)?;
                let stderr = String::from_utf8(output.stderr)?;

                assert_eq!(output.status.code(), Some(2), "{arguments:?}");
                assert!(output.stdout.is_empty(), "{arguments:?}");
                assert!(stderr.starts_with("error: "), "{stderr}");
                assert!(stderr.ends_with(&format!("\n\n{tip}\n")), "{stderr}");
            }
        }
    }
    Ok(())
}

#[test]
fn the_help_command_takes_no_pager_option() -> Result<(), Box<dyn Error>> {
    let output = run(COLUMNS, &["help", "--no-pager"])?;

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)?.contains("'--no-pager'"),
        "usage error"
    );
    Ok(())
}

#[test]
fn every_usage_shows_what_its_command_takes() -> Result<(), Box<dyn Error>> {
    for (command, help) in every_help()? {
        let expected = match command {
            None => vec![
                "gitserious [COMMAND]".to_owned(),
                "gitserious [OPTIONS]".to_owned(),
            ],
            Some("help") => vec!["gitserious help [COMMAND]".to_owned()],
            Some(command) => vec![format!("gitserious {command}")],
        };

        assert_eq!(usage(&help), expected, "{help}");
    }
    Ok(())
}

#[test]
fn only_the_root_lists_options() -> Result<(), Box<dyn Error>> {
    for (command, help) in every_help()? {
        let expected: &[&str] = match command {
            None => &["-h, --help", "-V, --version"],
            Some(_) => &[],
        };

        assert_eq!(flags(&help), expected, "{help}");
        assert!(!help.contains("Global options:"), "{help}");
    }
    Ok(())
}

#[test]
fn every_heading_lists_something() -> Result<(), Box<dyn Error>> {
    for (_, help) in every_help()? {
        for (heading, body) in sections(&help) {
            assert!(
                body.first().is_some_and(|line| !line.trim().is_empty()),
                "{heading:?} is empty: {help}"
            );
        }
    }
    Ok(())
}

#[test]
fn root_concise_help_points_to_the_help_command() -> Result<(), Box<dyn Error>> {
    let help = concise()?;

    assert!(
        help.starts_with(concat!(
            "gitserious v",
            env!("CARGO_PKG_VERSION"),
            "\n\nStructured commits that keep what the diff leaves out.\n\n"
        )),
        "{help}"
    );
    assert!(
        help.ends_with("\n\nUse `gitserious help` for more details.\n"),
        "{help}"
    );
    let rail: Vec<String> = help_pages()
        .into_iter()
        .filter_map(|page| page.topic)
        .collect();
    assert_eq!(
        command_names(&help),
        rail,
        "commands list in Help's rail order"
    );
    assert!(
        command_lines(&help).all(|line| !line.ends_with('.')),
        "{help}"
    );
    Ok(())
}

#[test]
fn only_the_concise_help_points_to_the_help_command() -> Result<(), Box<dyn Error>> {
    let pointer = "Use `gitserious help` for more details.";
    let overview = help_pages()
        .into_iter()
        .find(|page| page.topic.is_none())
        .ok_or("no Overview page")?;

    assert!(concise()?.contains(pointer));
    for help in [detailed(None)?, page_text(&overview, 80)] {
        assert!(!help.contains(pointer), "{help}");
    }
    Ok(())
}

#[test]
fn the_help_command_prints_the_overview_as_a_man_page() -> Result<(), Box<dyn Error>> {
    assert_eq!(
        detailed(None)?,
        format!(
            r"GITSERIOUS(1)                  gitserious Manual                 GITSERIOUS(1)

NAME
    gitserious - Structured commits that keep what the diff leaves out

SYNOPSIS
    gitserious [COMMAND]
    gitserious [OPTIONS]

DESCRIPTION
    gitserious is a git extension for recording why a change was made.
    Its commit command prompts for a structured message covering the
    intent of the change and the context behind it, then stores the
    result in the commit itself.

    The fields a message asks for come from a taxonomy. Each project
    chooses its taxonomies in gitserious.toml at the root of the
    repository, so every commit in the project follows the same
    conventions. Taxonomies you define yourself are kept in your
    Library and are available to all your projects. See
    gitserious-config(1).

    Run with no command in a terminal, gitserious opens its interactive
    interface. When standard input or output is not a terminal, it
    prints the concise help instead.

COMMANDS
    gitserious-commit(1)
        Create a commit with a structured message.

    gitserious-config(1)
        Configure gitserious and its behavior.

    gitserious-help(1)
        Display documentation for gitserious commands.

    gitserious-init(1)
        Initialize gitserious in the current repository.

OPTIONS
    -h, --help
        Print the concise help.

    -V, --version
        Print the version.

EXIT STATUS
    0   Success. This includes quitting without committing and running
        init in a repository that is already initialized.

    1   The command failed, and the reason is printed to stderr. commit
        and config also exit 1 when run without a terminal.

    2   The command line was invalid, such as an unknown command, an
        unknown option or an unexpected argument. The reason and a
        usage summary are printed to stderr.

ENVIRONMENT
    GITSERIOUS_NO_TUI
        Set to any value other than empty or 0 to keep gitserious out
        of its interactive interface, even in a terminal.

    XDG_CONFIG_HOME
        The base directory for the global configuration on Unix. If it
        is unset, empty or relative, ~/.config is used.

    COLUMNS
        The width for printed help when the terminal width is unknown.
        Help is never wider than 80 columns.

FILES
    gitserious.toml
        The project's taxonomy policy, at the root of the repository.

    .gitserious/
        Local state for the project, at the root of the repository.
        Ignored by git.

    $XDG_CONFIG_HOME/gitserious/config.toml
        Global settings and your taxonomy Library on Unix, including
        macOS.

    %APPDATA%\gitserious\config\config.toml
        Global settings and your taxonomy Library on Windows.

    $GIT_DIR/gitserious/draft.toml
        The unsent commit message. Each worktree keeps its own.

EXAMPLES
    gitserious init
        Set up gitserious in the current repository.

    gitserious commit
        Write a structured commit message for the current changes.

    gitserious help commit
        Show the manual for the commit command.

    GITSERIOUS_NO_TUI=1 gitserious help
        Print this page as text instead of opening it in the interface.

SEE ALSO
    gitserious-commit(1), gitserious-config(1), gitserious-help(1),
    gitserious-init(1), git(1)

gitserious {}                   2026-12-03                    GITSERIOUS(1)
",
            env!("CARGO_PKG_VERSION")
        )
    );
    Ok(())
}

#[test]
fn every_help_page_has_its_sections_in_order_with_bodies_indented_four_columns()
-> Result<(), Box<dyn Error>> {
    for command in COMMANDS {
        let help = detailed(command)?;
        let sections = sections(&help);
        let headings: Vec<&str> = sections.iter().map(|(heading, _)| *heading).collect();
        let mut ordered = headings.clone();
        ordered.sort_by_key(|heading| SECTIONS.iter().position(|known| known == heading));

        let usage = if command.is_none() {
            "SYNOPSIS"
        } else {
            "USAGE"
        };
        assert_eq!(headings.get(..2), Some(&["NAME", usage][..]), "{help}");
        assert!(
            headings.iter().all(|heading| SECTIONS.contains(heading)),
            "{help}"
        );
        assert_eq!(headings, ordered, "{help}");
        for (heading, body) in sections {
            assert!(
                body.iter()
                    .filter(|line| !line.is_empty())
                    .all(|line| line.starts_with("    ")),
                "{heading}: {help}"
            );
            assert!(
                body.first()
                    .is_some_and(|line| line.trim_start().len() + 4 == line.len()),
                "{heading} starts at column 4: {help}"
            );
        }
    }
    Ok(())
}

#[test]
fn command_help_is_a_man_page_named_after_its_command() -> Result<(), Box<dyn Error>> {
    for command in DOCUMENTED {
        let help = detailed(Some(command))?;
        let sections = sections(&help);
        let headings: Vec<&str> = sections.iter().map(|(heading, _)| *heading).collect();
        let name = sections
            .first()
            .and_then(|(_, body)| body.first())
            .map(|line| line.trim());

        assert_eq!(
            headings,
            ["NAME", "USAGE", "DESCRIPTION"],
            "{command}: {help}"
        );
        assert!(
            name.is_some_and(|name| name.starts_with(&format!("gitserious-{command} - "))
                && !name.ends_with('.')),
            "{command}: {help}"
        );
        assert!(!help.contains("gitserious help"), "{command}: {help}");
        for heading in ["Usage:", "Examples", "SYNOPSIS", "EXIT STATUS"] {
            assert!(!help.contains(heading), "{command}: {help}");
        }
    }
    Ok(())
}

#[test]
fn command_help_puts_each_argument_beside_its_description() -> Result<(), Box<dyn Error>> {
    let help = detailed(Some("help"))?;

    assert!(
        help.ends_with("\nARGUMENTS\n    [COMMAND]    The command to document\n"),
        "{help}"
    );
    Ok(())
}

#[test]
fn help_wraps_each_paragraph_to_the_terminal_width_up_to_80_columns() -> Result<(), Box<dyn Error>>
{
    let paragraph = "Commit opens the type picker when changes are staged, and the Commit \
                     page otherwise. You choose a type, write its properties, and review \
                     the exact message before gitserious passes it to `git commit`.";
    let arguments = ["help", "commit"];
    let wide = succeed_at(80, &arguments)?;

    assert_eq!(succeed_at(200, &arguments)?, wide);
    for (columns, help) in [(60, succeed_at(60, &arguments)?), (80, wide)] {
        let lines: Vec<_> = help
            .lines()
            .skip_while(|line| !line.starts_with("    Commit opens"))
            .take_while(|line| !line.is_empty())
            .collect();

        assert!(lines.len() > 1, "{columns}: {help}");
        assert!(lines.iter().all(|line| line.starts_with("    ")), "{help}");
        let words: Vec<&str> = lines.iter().map(|line| line.trim()).collect();
        assert_eq!(words.join(" "), paragraph, "{columns}: {help}");
        assert!(
            help.lines().all(|line| line.chars().count() <= columns),
            "{columns}: {help}"
        );
    }
    Ok(())
}

#[test]
fn help_for_an_unknown_command_is_a_usage_error_naming_the_valid_ones() -> Result<(), Box<dyn Error>>
{
    let output = run(COLUMNS, &["help", "nope"])?;
    let stderr = String::from_utf8(output.stderr)?;

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(stderr.contains("'nope'"), "{stderr}");
    for command in DOCUMENTED {
        assert!(stderr.contains(command), "{stderr}");
    }
    Ok(())
}

fn page_text(page: &HelpPage, width: u16) -> String {
    page.lines(width)
        .iter()
        .map(|line| line.to_string() + "\n")
        .collect()
}

#[test]
fn each_help_page_shows_what_its_help_command_prints_at_the_same_width()
-> Result<(), Box<dyn Error>> {
    let pages = help_pages();
    let documents = catalog();
    let topics: Vec<_> = pages.iter().map(|page| page.topic.as_deref()).collect();

    assert_eq!(
        topics,
        [
            None,
            Some("commit"),
            Some("config"),
            Some("help"),
            Some("init")
        ]
    );
    for (page, document) in pages.iter().zip(&documents) {
        let arguments = [&["help"][..], page.topic.as_deref().as_slice()].concat();
        for width in [50, 80, 120] {
            assert_eq!(
                page_text(page, width),
                print(document, usize::from(width)),
                "{topics:?} at {width}",
                topics = page.topic
            );
        }
        for width in [50, 80] {
            assert_eq!(
                succeed_at(width, &arguments)?,
                print(document, width),
                "{arguments:?} at {width}"
            );
        }
    }
    Ok(())
}

#[test]
fn help_pages_mark_headings_and_names_strong_and_leave_descriptions_plain() {
    for page in help_pages() {
        let spans: Vec<_> = page
            .lines(80)
            .into_iter()
            .flat_map(|line| line.spans)
            .filter(|span| !span.content.trim().is_empty())
            .collect();
        let strong: Vec<&str> = spans
            .iter()
            .filter(|span| span.style.add_modifier.contains(Modifier::BOLD))
            .map(|span| span.content.as_ref())
            .collect();
        let names: &[&str] = match page.topic.as_deref() {
            None => &[
                "NAME",
                "SYNOPSIS",
                "DESCRIPTION",
                "COMMANDS",
                "gitserious-commit(1)",
                "gitserious-config(1)",
                "gitserious-help(1)",
                "gitserious-init(1)",
                "OPTIONS",
                "-h, --help",
                "-V, --version",
                "EXIT STATUS",
                "0",
                "1",
                "2",
                "ENVIRONMENT",
                "GITSERIOUS_NO_TUI",
                "XDG_CONFIG_HOME",
                "COLUMNS",
                "FILES",
                "gitserious.toml",
                ".gitserious/",
                "$XDG_CONFIG_HOME/gitserious/config.toml",
                r"%APPDATA%\gitserious\config\config.toml",
                "$GIT_DIR/gitserious/draft.toml",
                "EXAMPLES",
                "gitserious init",
                "gitserious commit",
                "gitserious help commit",
                "GITSERIOUS_NO_TUI=1 gitserious help",
                "SEE ALSO",
            ],
            Some("help") => &["NAME", "USAGE", "DESCRIPTION", "ARGUMENTS", "[COMMAND]"],
            Some(_) => &["NAME", "USAGE", "DESCRIPTION"],
        };

        assert_eq!(strong, names, "{:?}", page.topic);
        if page.topic.is_none() {
            assert!(
                spans
                    .iter()
                    .any(|span| span.content == "Print the concise help."
                        && !span.style.add_modifier.contains(Modifier::BOLD)),
                "{spans:?}"
            );
        }
    }
}
