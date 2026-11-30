# gitserious

This crate is the entry-point to the `gitserious` command-line interface.

Run `gitserious` in a terminal for Home, Commit preview, Config, and Help.
`gitserious config` enters Config directly; `gitserious commit` enters the
Commit page. `gitserious help` and `gitserious help <command>` enter
Help. Stage changes with Git before starting a shell commit.
To keep gitserious out of the TUI on a terminal, set `GITSERIOUS_NO_TUI` to
any value but empty or `0`. `help` then prints its page, and `commit` and
`config` exit with an error, as [the CLI guide](../gitserious-cli/README.md)
describes.
See [the TUI guide](../gitserious-tui/README.md) for navigation and draft controls.
