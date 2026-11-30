# gitserious-cli

This crate is an internal component of `gitserious`.

The Rust API exposed here is unstable and may have breaking changes in any
release. The supported public interface is the `gitserious` command-line tool.

It owns CLI parsing, the words of every Help page, and user-facing output
coordination.

The taxonomy-first public surface is:

```text
gitserious
gitserious init
gitserious config
gitserious commit
gitserious help [<command>]
```

Configuration belongs to the reviewed TUI.

Bare `gitserious` opens the unified Home TUI in a terminal and prints the
concise help when redirected. Bare `config` enters the shell at Config, and
`commit` enters the shell at Commit. Redirected, `commit` and `config` exit 1
with `error: commit requires an interactive terminal` and
`error: configuration editing requires an interactive terminal`.

gitserious opens the TUI only when stdin and stdout are both terminals. To keep
it out of the TUI on a terminal as well, set `GITSERIOUS_NO_TUI` to any value
but empty or `0`. A harness that runs commands in a pseudo terminal needs this,
because its terminal passes the check and the TUI would wait for keys that
never come. With the variable set, `help` prints its page, bare `gitserious`
prints the concise help, and `commit` and `config` exit 1 with the errors
above. `init`, `-h`, `--help`, `-V`, and `--version` act the same either way.
The executable reads the variable and the streams once, in
`crates/gitserious/src/terminal.rs`, and passes the result to `parse` as
`interactive`.

Help has two tiers. `gitserious -h` and `gitserious --help` print the concise
help to stdout, in clap's format, ending with
``Use `gitserious help` for more details.`` `gitserious help` prints the
Overview, and `gitserious help <command>` prints the command's page. Both are
man pages, described below. In a terminal, `help` opens the shell at Help, on
the command's page or the Overview. Redirected, it prints that page. Printed
help wraps to the terminal's width, else to `COLUMNS`, and at most to 100
columns.

`-h`, `--help`, `-V`, and `--version` belong to `gitserious` itself and are
listed under `Options:` in the concise help and under OPTIONS on the Overview.
`gitserious -V` and `gitserious --version` print `gitserious <version>` to
stdout. Commands take none of these flags, so `gitserious config -h` and
`gitserious -V config` are usage errors. The error ends with the way out. For a
help flag that is
``Use `gitserious help <command>` for command-specific documentation.``, with
the command named. For a version flag it is
``Use `gitserious --version` without a command to print the version.``

The root takes a command or one of its options, never both, so its usage
reads `gitserious [COMMAND]` above `gitserious [OPTIONS]`. A command's usage
shows no `[OPTIONS]`.

## Help pages are man pages

`help::catalog` builds one `HelpDocument` for each Help page from clap's
`Command`: the Overview first, then each command alphabetically. The words come
from the doc comments on the `Command` variants in `src/commands/mod.rs`, so a
new command gets a page with no other change.

A page is a list of sections in the order below. `catalog` leaves out a section
with nothing in it, so every page has NAME and USAGE and no section is empty.

| Section | Holds | Read from | Appears on |
|---|---|---|---|
| NAME | `gitserious - <summary>`, or `gitserious-<command> - <summary>`, without the summary's closing period | `get_about` | every page |
| USAGE | the usage lines without clap's `Usage:` prefix | `render_usage` | every page |
| DESCRIPTION | the long about after its first paragraph, which NAME already shows | `get_long_about` | a page whose long about has more than one paragraph, which is every command's page and not the Overview |
| COMMANDS | each subcommand's name and summary, alphabetically | `get_subcommands` | the Overview |
| ARGUMENTS | each positional argument and its help | `get_positionals` | the `help` page, for `[COMMAND]` |
| OPTIONS | each flag that is not hidden, as `-h, --help`, and its help | the arguments that are not positional | the Overview |

Each section's body is one of the three `HelpBody` shapes. USAGE is `Lines`,
which never wrap. NAME and DESCRIPTION are `Paragraphs`, which wrap and have a
blank line between them. COMMANDS, ARGUMENTS, and OPTIONS are `Entries`, each a
term and its detail.

`help::print` lays a page out to a given width with these rules:

- A heading is uppercase, starts at column 0, and has no colon.
- A body starts 4 columns right of its heading and wraps at the width minus 4.
  Wrapped lines keep the indent.
- One blank line separates two sections.
- Prose wraps greedily and breaks only between words. A word longer than the
  line gets a line of its own.
- Entries put each detail in one column, 4 columns past the section's widest
  term. A long detail wraps under its own column.

`gitserious help init` prints this at 80 columns:

```text
NAME
    gitserious-init - Initialize repository-local gitserious policy

USAGE
    gitserious init

DESCRIPTION
    Init writes `gitserious.toml` at the root of the current Git repository. It
    holds complete copies of the taxonomies your Library gives new projects. The
    Library's default taxonomy becomes the project default.

    An existing `gitserious.toml` is never rewritten.
```

`gitserious help` prints the Overview:

```text
NAME
    gitserious - Structured commits that keep what the diff leaves out

USAGE
    gitserious [COMMAND]
    gitserious [OPTIONS]

COMMANDS
    commit    Author and create a durable commit from the staged index
    config    Interactively configure taxonomy policy
    help      Open a command's documentation in Help
    init      Initialize repository-local gitserious policy

OPTIONS
    -h, --help       Print the concise help
    -V, --version    Print the version
```

## Help reaches the TUI once, as plain data

The CLI and the TUI do not depend on each other, so each crate owns its own
copy of a page's shape. `gitserious_cli::help` defines `HelpDocument`,
`HelpSection`, `HelpBody`, and `HelpEntry`. `gitserious_tui` exports
`HelpPage` and its own `HelpSection`, `HelpBody`, and `HelpEntry`. The
executable's `src/help.rs` maps each document to a page field for field.
`main` calls its `help_pages` once, before the TUI starts, and passes the pages
to `RatatuiInteractiveUi::at`. After that, no CLI code runs in the TUI.

Only words and structure cross. No ANSI escape and no style flag crosses the
boundary. Each side lays out the page itself, `help::print` for printed help
and `HelpPage::lines` for the TUI, with the same sections, indent, wrapping,
and entry column. The TUI styles a page from its structure. Headings and entry
terms are bold, bodies use the text color, and entry details are dim. It wraps
a page to its pane, at most to 80 columns, and draws
`gitserious help: <command>`, or `gitserious help` on the Overview, above the
page.

`each_help_page_shows_what_its_help_command_prints_at_the_same_width` in
`crates/gitserious/tests/help.rs` keeps the two layouts in step. For each page,
the TUI's text equals `print` of its document at the same width.
