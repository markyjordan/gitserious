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
``Use `gitserious help [COMMAND]` to read the full manual.`` `gitserious help`
prints the Overview, and `gitserious help <command>` prints the command's page.
Both are man pages, described below. In a terminal, `help` opens the shell at
Help, on the command's page or the Overview. Redirected, it prints that page.
Printed help wraps to the terminal's width, else to `COLUMNS`, and at most to
100 columns.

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
shows no `[OPTIONS]`. The concise help lists the forms on their own lines
below `Usage:`, as SYNOPSIS does. A usage error keeps clap's layout, with the
first form beside `Usage:`.

## Help pages are man pages

`help::catalog` builds one man page, a `ManPage`, for each Help page from
clap's `Command`: the Overview first, then each command alphabetically. NAME,
SYNOPSIS, COMMANDS, and OPTIONS come from clap. The summaries come from the doc
comments on the `Command` variants in `src/commands/mod.rs`, so a new command
gets a line in the Overview's COMMANDS and SEE ALSO with no other change. The
rest of a page says what clap has no field for, so its `Manual` in
`src/help/manuals.rs` holds it. `manuals::manual` finds a page's manual by the
page's name, as `gitserious-commit`. A command without one still gets a page of
what clap knows, and `every_page_has_a_written_manual` fails until it has one.

A page has a `Frame` for its header and footer, then the sections below in
the order man-pages(7) gives them. COMMANDS, which man-pages(7) does not name,
follows DESCRIPTION. `catalog` leaves out a section with nothing in it, so no
section is empty.

| Section | Holds | Read from |
|---|---|---|
| NAME | `gitserious - <summary>`, or `gitserious-<command> - <summary>`, without the summary's closing period | `get_about` |
| SYNOPSIS | the usage lines without clap's `Usage:` prefix | `render_usage` |
| DESCRIPTION | what the command does, in paragraphs | the manual's `description` |
| COMMANDS | each subcommand's page, as `gitserious-<command>(1)`, and its summary as a sentence, alphabetically | `get_subcommands` |
| OPTIONS | each positional argument by name, as `COMMAND`, with the values it takes, then each flag, as `-h, --help`, each with its help as a sentence | `get_positionals`, `get_possible_values`, and the arguments that are not positional |
| EXIT STATUS | each exit code and when the command exits with it | the manual's `exit_status` |
| ENVIRONMENT | each variable the command reads and what it changes | the manual's `environment` |
| FILES | each file the command reads or writes and what it holds | the manual's `files` |
| EXAMPLES | a command line and what it does | the manual's `examples` |
| REPORTING BUGS | where to report a bug, on the Overview only | the manual's `reporting_bugs` |
| SEE ALSO | each subcommand's page, then the pages the manual names | `get_subcommands`, then the manual's `see_also` |

Each section's body is one of the four `Body` shapes. SYNOPSIS is `Lines`,
which never wrap. NAME, DESCRIPTION, and REPORTING BUGS are `Paragraphs`,
which wrap and have a blank line between them. SEE ALSO is `References`, each
a page's name and section, listed in one paragraph and set apart by commas.
The rest are `Tagged`, man's tagged paragraphs. The `Frame` names its own page
the same way, so a view never parses `GITSERIOUS-INIT(1)` back into a name and
a section.

`gitserious_manpage::layout` lays a page out to a given width as man lays out
a page, and `help::print` joins its lines:

- The header shows the title at both ends and the manual's name in the middle.
  The footer shows the source, the date in the middle, and the title.
- The middle part is centered on the width. The right end stops 2 columns
  short of it, so at 80 columns both lines are 78 wide.
- A heading is uppercase, starts at column 0, and has no colon.
- A body starts 4 columns right of its heading. Text wraps at 71 columns, or 2
  short of a narrower width. Wrapped lines keep the indent.
- One blank line separates two sections, and the header and the footer from
  the sections.
- Prose wraps greedily and breaks only between words. A word longer than the
  line gets a line of its own. Words joined by a no-break space (U+00A0), as in
  `git\u{a0}add\u{a0}-p`, stay on one line and print with a plain space.
- Tagged entries have a blank line between them. Each detail starts on the
  line below its term, 4 columns in. A term narrower than 4 columns shares its
  line with the detail, which still starts 4 columns in.

`crates/gitserious/tests/pages/` holds every page as `help` prints it at 80
columns, and `each_man_page_prints_as_written` checks each one. The Overview,
which `gitserious help` prints, opens:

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
gitserious 0.1.0                   2026-12-04                    GITSERIOUS(1)
```

`cargo xtask build man`, or `just build man`, writes the same pages as roff to
`target/man/man1`, one file per page, as `gitserious-commit.1`. The roff
keeps each page's sections in order and leaves the layout to man. Terms and
the pages SEE ALSO names are bold, and every dash is `\-`, so an option in
prose copies as typed.

## Help reaches the TUI once, as plain data

The CLI writes the help because it is the only crate with clap's `Command`,
which knows every command, argument, and flag. The page's shape belongs to
neither adapter. `gitserious-manpage` defines `ManPage`, `Frame`, `Section`,
`Body`, and `Entry`, depends on no workspace crate, and both the CLI and the
TUI depend on it. `main` calls `help::catalog` once, before the TUI starts,
and passes the pages to `RatatuiInteractiveUi::at`. After that, no CLI code
runs in the TUI.

Only words and structure cross. No ANSI escape and no style flag crosses the
boundary. Both sides lay a page out with `gitserious_manpage::layout`, so they
share one header, set of sections, indent, wrapping, and footer, measured in
terminal columns. Each line is a list of runs, and each run's role says whether
it is a heading, a term, or plain text. `help::print` joins the runs. The TUI
draws headings and terms bold and everything else in the text color. It lays a
page out to its pane, at most to 80 columns, and draws nothing above the page.
