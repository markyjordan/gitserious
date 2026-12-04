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
new command gets a page, and a line in the Overview's COMMANDS and SEE ALSO,
with no other change. A man page's DESCRIPTION, EXAMPLES, EXIT STATUS,
ENVIRONMENT, FILES, and the end of SEE ALSO say what clap has no field for, so
its `Manual` in `src/help/manuals.rs` holds them. `manuals::manual` finds a
page's manual by the page's name. A page with a manual is a man page, and a
command without one keeps the older layout below.

A page is a list of sections in the order below. `catalog` leaves out a section
with nothing in it, so no section is empty. A man page's `HelpFrame` gives it
a header and a footer, and it names its usage SYNOPSIS. A command's page
without a manual has no frame and names its usage USAGE.

| Section | Holds | Read from | Appears on |
|---|---|---|---|
| NAME | `gitserious - <summary>`, or `gitserious-<command> - <summary>`, without the summary's closing period | `get_about` | every page |
| SYNOPSIS | the usage lines without clap's `Usage:` prefix | `render_usage` | every man page |
| USAGE | the usage lines without clap's `Usage:` prefix | `render_usage` | a command's page without a manual |
| DESCRIPTION | the manual's paragraphs, or for a page without a manual, the long about after its first paragraph, which NAME already shows | `get_long_about`, or the manual's `description` | every page |
| COMMANDS | each subcommand's page, as `gitserious-<command>(1)`, and its summary as a sentence, alphabetically | `get_subcommands` | a man page whose command has subcommands, which is the Overview |
| ARGUMENTS | each positional argument and its help | `get_positionals` | a command's page without a manual that takes one, which no page does now |
| OPTIONS | each positional argument by name, as `COMMAND`, with the values it takes, then each flag, as `-h, --help`, each with its help as a sentence | `get_positionals`, `get_possible_values`, and the arguments that are not positional | a man page whose command takes arguments, which is the Overview and the `help` page |
| EXAMPLES | a command line and what it does | the manual's `examples` | a man page whose manual has them |
| EXIT STATUS | each exit code and when gitserious exits with it | the manual's `exit_status` | a man page whose manual has them |
| ENVIRONMENT | each variable gitserious reads and what it changes | the manual's `environment` | a man page whose manual has them |
| FILES | each file gitserious reads or writes and what it holds | the manual's `files` | a man page whose manual has them |
| SEE ALSO | each subcommand's page, then the pages the manual names | `get_subcommands`, then the manual's `see_also` | every man page |

Each section's body is one of the four `HelpBody` shapes. SYNOPSIS and USAGE
are `Lines`, which never wrap. NAME and DESCRIPTION are `Paragraphs`, which
wrap and have a blank line between them, as is SEE ALSO. ARGUMENTS is
`Entries`, each a term and its detail in a column. A man page's COMMANDS,
OPTIONS, EXAMPLES, EXIT STATUS, ENVIRONMENT, and FILES are `Tagged`, man's
tagged paragraphs.

`help::print` lays a page out to a given width with these rules:

- A heading is uppercase, starts at column 0, and has no colon.
- A body starts 4 columns right of its heading and wraps at the width minus 4.
  Wrapped lines keep the indent.
- One blank line separates two sections.
- Prose wraps greedily and breaks only between words. A word longer than the
  line gets a line of its own. Words joined by a no-break space (U+00A0), as in
  `git\u{a0}add\u{a0}-p`, stay on one line and print with a plain space.
- Entries put each detail in one column, 4 columns past the section's widest
  term. A long detail wraps under its own column.
- Tagged entries have a blank line between them. Each detail starts on the
  line below its term, 4 columns in. A term narrower than 4 columns shares its
  line with the detail, which still starts 4 columns in.

A framed page is laid out as man lays out a page:

- The header shows the title at both ends and the manual's name in the middle.
  The footer shows the source, the date in the middle, and the title.
- The middle part is centered on the width. The right end stops 2 columns
  short of it, so at 80 columns both lines are 78 wide.
- Text wraps at 71 columns, or 2 short of a narrower width.

`gitserious help init` prints this at 80 columns:

```text
NAME
    gitserious-init - Initialize gitserious in the current repository

USAGE
    gitserious init

DESCRIPTION
    Init writes `gitserious.toml` at the root of the current Git repository. It
    holds complete copies of the taxonomies your Library gives new projects. The
    Library's default taxonomy becomes the project default.

    An existing `gitserious.toml` is never rewritten.
```

`gitserious help` prints the Overview. `crates/gitserious/tests/pages/` holds
each man page as `help` prints it at 80 columns, and
`each_man_page_prints_as_written` checks every one. The Overview opens:

```text
GITSERIOUS(1)                  Gitserious Manual                 GITSERIOUS(1)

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
```

A term narrower than the indent shares its line, as in EXIT STATUS:

```text
EXIT STATUS
    0   Success. This includes quitting without committing and running
        init in a repository that is already initialized.
```

The footer closes the page:

```text
gitserious 0.1.0                   2026-12-03                    GITSERIOUS(1)
```

## Help reaches the TUI once, as plain data

The CLI and the TUI do not depend on each other, so each crate owns its own
copy of a page's shape. `gitserious_cli::help` defines `HelpDocument`,
`HelpFrame`, `HelpSection`, `HelpBody`, and `HelpEntry`. `gitserious_tui`
exports `HelpPage` and its own `HelpFrame`, `HelpSection`, `HelpBody`, and
`HelpEntry`. The
executable's `src/help.rs` maps each document to a page field for field.
`main` calls its `help_pages` once, before the TUI starts, and passes the pages
to `RatatuiInteractiveUi::at`. After that, no CLI code runs in the TUI.

Only words and structure cross. No ANSI escape and no style flag crosses the
boundary. Each side lays out the page itself, `help::print` for printed help
and `HelpPage::lines` for the TUI, with the same sections, indent, wrapping,
and entry column. The TUI styles a page from its structure. Headings and terms
are bold, bodies and tagged details use the text color, and entry details are
dim. It wraps a page to its pane, at most to 80 columns, and draws nothing
above the page.

`each_help_page_shows_what_its_help_command_prints_at_the_same_width` in
`crates/gitserious/tests/help.rs` keeps the two layouts in step. For each page,
the TUI's text equals `print` of its document at the same width.
