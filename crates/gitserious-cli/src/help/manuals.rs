//! The words of each man page that clap has no field for.

/// What a man page says beyond NAME, SYNOPSIS, COMMANDS, and OPTIONS, which come from clap.
pub(super) struct Manual {
    pub(super) description: &'static [&'static str],
    pub(super) examples: &'static [(&'static str, &'static str)],
    pub(super) exit_status: &'static [(&'static str, &'static str)],
    pub(super) environment: &'static [(&'static str, &'static str)],
    pub(super) files: &'static [(&'static str, &'static str)],
    /// The pages SEE ALSO names after the pages of the command's own subcommands.
    pub(super) see_also: &'static [&'static str],
}

/// The manual of the page named `page`, as `gitserious` or `gitserious-commit`, once it is
/// written.
pub(super) fn manual(page: &str) -> Option<&'static Manual> {
    match page {
        "gitserious" => Some(&OVERVIEW),
        _ => None,
    }
}

const OVERVIEW: Manual = Manual {
    description: &[
        "gitserious is a git extension for recording why a change was made. Its commit command \
         prompts for a structured message covering the intent of the change and the context behind \
         it, then stores the result in the commit itself.",
        "The fields a message asks for come from a taxonomy. Each project chooses its taxonomies \
         in gitserious.toml at the root of the repository, so every commit in the project follows \
         the same conventions. Taxonomies you define yourself are kept in your Library and are \
         available to all your projects. See gitserious-config(1).",
        "Run with no command in a terminal, gitserious opens its interactive interface. When \
         standard input or output is not a terminal, it prints the concise help instead.",
    ],
    examples: &[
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
    ],
    exit_status: &[
        (
            "0",
            "Success. This includes quitting without committing and running init in a repository \
             that is already initialized.",
        ),
        (
            "1",
            "The command failed, and the reason is printed to stderr. commit and config also exit \
             1 when run without a terminal.",
        ),
        (
            "2",
            "The command line was invalid, such as an unknown command, an unknown option or an \
             unexpected argument. The reason and a usage summary are printed to stderr.",
        ),
    ],
    environment: &[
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
    ],
    files: &[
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
    ],
    see_also: &["git(1)"],
};
