use std::ffi::OsString;
use std::process::ExitCode;

use clap::builder::StyledStr;
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{CommandFactory, FromArgMatches, Parser};

use crate::commands::Command;
use crate::help;
use crate::invocation::{Answer, Destination, Invocation};

const HELP_WIDTH: usize = 80;

/// Clap's help template with the version above the description, a blank line between them, and
/// the usage forms below their heading as SYNOPSIS lists them.
const CONCISE_TEMPLATE: &str = "\
{name} {version}

{about-with-newline}
{usage-heading}
{usage}

{all-args}{after-help}";

#[derive(Debug, Parser)]
#[command(
    name = "gitserious",
    bin_name = "gitserious",
    version,
    about = "Structured commits that keep what the diff leaves out.",
    disable_colored_help = true,
    max_term_width = HELP_WIDTH,
    disable_help_flag = true,
    disable_version_flag = true,
    args_conflicts_with_subcommands = true,
    disable_help_subcommand = true,
    after_help = "Use `gitserious help [COMMAND]` to read the full manual.",
    subcommand_required = false
)]
struct Cli {
    #[arg(
        short = 'h',
        long = "help",
        conflicts_with = "print_version",
        help = "Print the concise help"
    )]
    print_help: bool,
    #[arg(short = 'V', long = "version", help = "Print the version")]
    print_version: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

/// Parses `arguments` for a session that may open the TUI when `interactive`.
pub fn parse<I, T>(arguments: I, interactive: bool) -> Invocation
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let arguments: Vec<OsString> = arguments.into_iter().map(Into::into).collect();
    let cli = match root()
        .try_get_matches_from(&arguments)
        .and_then(|matches| Cli::from_arg_matches(&matches))
    {
        Ok(cli) => cli,
        Err(error) => return rejected(error, &arguments),
    };
    if cli.print_help {
        return Invocation::Answer(Answer::Print(concise()));
    }
    if cli.print_version {
        return Invocation::Answer(Answer::Print(root().render_version()));
    }
    match cli.command {
        Some(Command::Help { command }) => documentation(command, interactive),
        None if !interactive => Invocation::Answer(Answer::Print(concise())),
        None => Invocation::Open(Destination::Home),
        Some(Command::Init) => Invocation::Init,
        Some(Command::Config) => Invocation::Open(Destination::Config),
        Some(Command::Commit) => Invocation::Open(Destination::Commit),
    }
}

/// Clap's usage error, closed by the way out when a command was given a flag only gitserious takes.
fn rejected(mut error: clap::Error, arguments: &[OsString]) -> Invocation {
    let message = match root_flag_tip(&error, arguments) {
        Some(tip) => {
            // Clap would suggest passing the flag to `help` as a value after `--`.
            error.remove(ContextKind::Suggested);
            format!("{}\n\n{tip}\n", error.to_string().trim_end())
        }
        None => error.to_string(),
    };
    Invocation::Answer(Answer::Reject {
        message,
        code: exit_code(error.exit_code()),
    })
}

/// Clap names the root flag a command was given: the flag before the command conflicts with it,
/// and a command does not know the flag after it.
fn root_flag_tip(error: &clap::Error, arguments: &[OsString]) -> Option<String> {
    let flag = match error.kind() {
        ErrorKind::ArgumentConflict if error.get(ContextKind::InvalidSubcommand).is_some() => {
            error.get(ContextKind::PriorArg)
        }
        ErrorKind::UnknownArgument => error.get(ContextKind::InvalidArg),
        _ => None,
    };
    let Some(ContextValue::String(flag)) = flag else {
        return None;
    };
    match flag.as_str() {
        "-h" | "--help" => Some(format!(
            "Use `gitserious help {}` for command-specific documentation.",
            documented_command(arguments).unwrap_or("<COMMAND>")
        )),
        "-V" | "--version" => {
            Some("Use `gitserious --version` without a command to print the version.".to_owned())
        }
        _ => None,
    }
}

/// The last argument that names a command, which `help commit -h` asks to document.
fn documented_command(arguments: &[OsString]) -> Option<&str> {
    let root = root();
    arguments
        .iter()
        .skip(1)
        .rev()
        .filter_map(|argument| argument.to_str())
        .find(|argument| root.find_subcommand(argument).is_some())
}

/// The command line as the CLI parses and prints it, where `help` takes only a command's name.
#[must_use]
pub fn root() -> clap::Command {
    let root = Cli::command();
    let names: Vec<String> = root
        .get_subcommands()
        .map(|command| command.get_name().to_owned())
        .collect();
    with_root_usage(root.mut_subcommand("help", |help| {
        help.mut_arg("command", |command| {
            command.value_parser(names).hide_possible_values(true)
        })
    }))
}

/// The root takes a command or one of its options, never both. Clap would list the options form
/// first and leave out `[OPTIONS]`, because the root's only options are help and version.
fn with_root_usage(root: clap::Command) -> clap::Command {
    let usage = root_usage(&root).join("\n       ");
    root.override_usage(StyledStr::from(usage))
}

/// The root's usage forms, styled as clap styles a usage.
fn root_usage(root: &clap::Command) -> [String; 2] {
    let styles = root.get_styles();
    let (literal, placeholder) = (styles.get_literal(), styles.get_placeholder());
    let name = root.get_name();
    ["[COMMAND]", "[OPTIONS]"]
        .map(|form| format!("{literal}{name}{literal:#} {placeholder}{form}{placeholder:#}"))
}

/// What `-h` and `--help` print: the version, then the root's summary, which points to
/// `gitserious help [COMMAND]`.
fn concise() -> String {
    let root = root();
    let usage = root_usage(&root).map(|form| format!("  {form}")).join("\n");
    let help = root
        .override_usage(StyledStr::from(usage))
        .help_template(CONCISE_TEMPLATE)
        .render_help();
    format!("{}\n", help.to_string().trim_end())
}

/// Answers `help [<command>]`, its command one that exists, for a session that may open the TUI
/// when `interactive`.
fn documentation(command: Option<String>, interactive: bool) -> Invocation {
    if interactive {
        Invocation::Open(Destination::Help { command })
    } else {
        Invocation::Answer(Answer::Print(help::print(
            &help::documenting(command.as_deref()),
            help_width(),
        )))
    }
}

/// The width clap wraps help to: the terminal's, else `COLUMNS`, and at most 80.
fn help_width() -> usize {
    terminal_size::terminal_size()
        .map(|(width, _)| usize::from(width.0))
        .or_else(|| std::env::var("COLUMNS").ok()?.parse().ok())
        .unwrap_or(HELP_WIDTH)
        .min(HELP_WIDTH)
}

fn exit_code(code: i32) -> ExitCode {
    u8::try_from(code).map_or(ExitCode::FAILURE, ExitCode::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invocations(arguments: &[&str]) -> [Invocation; 2] {
        let arguments = || std::iter::once("gitserious").chain(arguments.iter().copied());
        [parse(arguments(), true), parse(arguments(), false)]
    }

    fn open(destination: Destination) -> Invocation {
        Invocation::Open(destination)
    }

    fn help_on(command: Option<&str>) -> Invocation {
        open(Destination::Help {
            command: command.map(str::to_owned),
        })
    }

    fn print(text: String) -> Invocation {
        Invocation::Answer(Answer::Print(text))
    }

    fn printed_long(command: Option<&str>) -> Invocation {
        print(help::print(&help::documenting(command), help_width()))
    }

    #[test]
    fn commands_select_a_destination_and_commit_does_not_author() {
        let concise = print(concise());
        let table = [
            (&[][..], [open(Destination::Home), concise]),
            (&["init"], [Invocation::Init, Invocation::Init]),
            (
                &["config"],
                [open(Destination::Config), open(Destination::Config)],
            ),
            (
                &["commit"],
                [open(Destination::Commit), open(Destination::Commit)],
            ),
        ];

        for (arguments, expected) in table {
            assert_eq!(invocations(arguments), expected, "{arguments:?}");
        }
    }

    #[test]
    fn the_help_command_opens_help_on_a_terminal_and_prints_when_redirected() {
        let table = [
            (&["help"][..], [help_on(None), printed_long(None)]),
            (
                &["help", "config"],
                [help_on(Some("config")), printed_long(Some("config"))],
            ),
            (
                &["help", "help"],
                [help_on(Some("help")), printed_long(Some("help"))],
            ),
        ];

        for (arguments, expected) in table {
            assert_eq!(invocations(arguments), expected, "{arguments:?}");
        }
        assert_ne!(
            invocations(&["--help"])[1],
            invocations(&["help"])[1],
            "`--help` is concise and redirected `help` is long"
        );
    }

    #[test]
    fn the_root_help_and_version_flags_print_on_stdout_whatever_the_terminal() {
        let concise = print(concise());
        let version = print(format!("gitserious {}\n", env!("CARGO_PKG_VERSION")));

        for (flag, expected) in [
            ("-h", &concise),
            ("--help", &concise),
            ("-V", &version),
            ("--version", &version),
        ] {
            assert_eq!(
                invocations(&[flag]),
                [expected.clone(), expected.clone()],
                "{flag}"
            );
        }
    }

    #[test]
    fn root_flags_with_a_command_are_usage_errors_that_name_the_way_out() {
        let version = "Use `gitserious --version` without a command to print the version.";
        for (command, documented) in [
            (&["init"][..], "init"),
            (&["config"], "config"),
            (&["commit"], "commit"),
            (&["help"], "help"),
            (&["help", "commit"], "commit"),
            (&["nope"], "<COMMAND>"),
        ] {
            let help =
                format!("Use `gitserious help {documented}` for command-specific documentation.");
            for (flag, tip) in [
                ("-h", help.as_str()),
                ("--help", &help),
                ("-V", version),
                ("--version", version),
            ] {
                let mut placements = vec![[&[flag], command].concat()];
                if documented != "<COMMAND>" {
                    placements.push([command, &[flag]].concat());
                }
                for arguments in placements {
                    for invocation in invocations(&arguments) {
                        let Invocation::Answer(Answer::Reject { message, code }) = invocation
                        else {
                            unreachable!("{arguments:?} is a usage error");
                        };
                        assert_eq!(code, ExitCode::from(2), "{arguments:?}");
                        assert!(message.starts_with("error: "), "{message}");
                        assert!(message.ends_with(&format!("\n\n{tip}\n")), "{message}");
                        assert!(!message.contains("tip:"), "{message}");
                    }
                }
            }
        }
    }

    #[test]
    fn usage_errors_reject_with_the_clap_message_and_code_two() {
        for arguments in [
            &["unknown"][..],
            &["init", "extra"],
            &["init", "--taxonomy", "research"],
            &["commit", "--type", "feat"],
            &["commit", "--template", "default"],
            &["config", "fork"],
            &["help", "unknown"],
            &["-h", "-V"],
        ] {
            for invocation in invocations(arguments) {
                let Invocation::Answer(Answer::Reject { message, code }) = invocation else {
                    unreachable!("{arguments:?} is a usage error");
                };
                assert_eq!(code, ExitCode::from(2), "{arguments:?}");
                assert!(message.starts_with("error: "), "{message}");
                assert!(!message.contains("\nUse `gitserious"), "{message}");
            }
        }
    }

    #[test]
    fn the_root_usage_lists_the_command_form_then_the_options_form() {
        let mut root = root();

        assert_eq!(
            root.render_usage().to_string(),
            "Usage: gitserious [COMMAND]\n       gitserious [OPTIONS]"
        );
        root.build();
        let commit = root
            .find_subcommand_mut("commit")
            .map(clap::Command::render_usage);
        assert_eq!(
            commit.map(|usage| usage.to_string()).as_deref(),
            Some("Usage: gitserious commit")
        );
    }
}
