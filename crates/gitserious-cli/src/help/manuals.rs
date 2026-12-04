//! The words of each man page that clap has no field for.

/// What a man page says beyond NAME, SYNOPSIS, COMMANDS, and OPTIONS, which come from clap.
pub(super) struct Manual {
    pub(super) description: &'static [&'static str],
    pub(super) examples: &'static [(&'static str, &'static str)],
    pub(super) exit_status: &'static [(&'static str, &'static str)],
    pub(super) environment: &'static [(&'static str, &'static str)],
    pub(super) files: &'static [(&'static str, &'static str)],
    pub(super) reporting_bugs: &'static [&'static str],
    /// The pages SEE ALSO names after the pages of the command's own subcommands.
    pub(super) see_also: &'static [&'static str],
}

/// The manual of the page named `page`, as `gitserious` or `gitserious-commit`. A command
/// without one still gets a page of what clap knows about it.
pub(super) fn manual(page: &str) -> &'static Manual {
    match page {
        "gitserious" => &OVERVIEW,
        "gitserious-commit" => &COMMIT,
        "gitserious-config" => &CONFIG,
        "gitserious-help" => &HELP,
        "gitserious-init" => &INIT,
        _ => &UNWRITTEN,
    }
}

const UNWRITTEN: Manual = Manual {
    description: &[],
    examples: &[],
    exit_status: &[],
    environment: &[],
    files: &[],
    reporting_bugs: &[],
    see_also: &["gitserious(1)"],
};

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
    reporting_bugs: &[concat!(
        "Report bugs at ",
        env!("CARGO_PKG_REPOSITORY"),
        "/issues."
    )],
    see_also: &["git(1)"],
};

const COMMIT: Manual = Manual {
    description: &[
        "gitserious commit opens the Commit page in the interactive interface. You choose a commit \
         type from the project's taxonomies, fill in the properties that type asks for, and review \
         the exact message before gitserious passes it to git commit. Git runs its hooks as usual \
         and keeps the message exactly as you reviewed it.",
        "Only staged changes are committed. The Commit page can stage whole files or all tracked \
         changes. To stage part of a file, run git\u{a0}add\u{a0}-p first.",
        "If you quit partway through, gitserious saves your message as a draft and offers it back \
         the next time you run commit in the same worktree.",
        "Commit needs gitserious.toml at the root of the repository. Without it, the Commit page \
         offers to initialize gitserious, and outside a git repository it offers to create one as \
         well. If gitserious.toml exists but does not load, the Commit page can open it in git's \
         editor so you can fix it.",
        "Commit will not start during a merge, cherry-pick or revert, or while a rebase is stopped \
         on conflicts. Finish or abort the operation with git first.",
        "Commit requires a terminal.",
    ],
    examples: &[
        (
            "git add src/parser.rs && gitserious commit",
            "Stage one file, then write a structured commit for it.",
        ),
        (
            "git add -p && gitserious commit",
            "Stage parts of files, then commit them.",
        ),
    ],
    exit_status: &[
        (
            "0",
            "The interface closed normally, whether or not a commit was made. If git rejects the \
             commit, for example in a hook, the reason is shown on the Commit page.",
        ),
        (
            "1",
            "gitserious failed, or commit was run without a terminal. The reason is printed to \
             stderr.",
        ),
        (
            "2",
            "The command line was invalid, such as an unexpected argument.",
        ),
    ],
    environment: &[],
    files: &[
        (
            "gitserious.toml",
            "The project's taxonomies, at the root of the repository.",
        ),
        (
            "$GIT_DIR/gitserious/draft.toml",
            "The saved draft. Each worktree keeps its own.",
        ),
    ],
    reporting_bugs: &[],
    see_also: &[
        "gitserious(1)",
        "gitserious-config(1)",
        "gitserious-init(1)",
        "git-commit(1)",
        "git-add(1)",
    ],
};

const CONFIG: Manual = Manual {
    description: &[
        "gitserious config opens the Config page in the interactive interface. It has two \
         sections, Project and Library.",
        "Project shows the taxonomies in this repository's gitserious.toml. Config does not change \
         them. To change a project's taxonomies, edit gitserious.toml. In a repository without \
         gitserious.toml, Project offers to initialize gitserious.",
        "Library holds your own taxonomies, stored in your global configuration. gitserious init \
         copies the taxonomies your Library gives new projects into each new project. Changing the \
         Library never changes a project that already exists.",
        "While you edit a Library item, Ctrl+W saves it and Esc discards the edit. Copies, \
         reorders and confirmed deletions are saved immediately.",
        "Config requires a terminal.",
    ],
    examples: &[],
    exit_status: &[
        ("0", "The interface closed normally."),
        (
            "1",
            "gitserious failed, or config was run without a terminal. The reason is printed to \
             stderr.",
        ),
        (
            "2",
            "The command line was invalid, such as an unexpected argument.",
        ),
    ],
    environment: &[(
        "XDG_CONFIG_HOME",
        "The base directory for the global configuration on Unix. If it is unset, empty or \
             relative, ~/.config is used.",
    )],
    files: &[
        (
            "gitserious.toml",
            "The project's taxonomies, at the root of the repository.",
        ),
        (
            "$XDG_CONFIG_HOME/gitserious/config.toml",
            "Global settings and your Library on Unix, including macOS.",
        ),
        (
            r"%APPDATA%\gitserious\config\config.toml",
            "Global settings and your Library on Windows.",
        ),
    ],
    reporting_bugs: &[],
    see_also: &[
        "gitserious(1)",
        "gitserious-init(1)",
        "gitserious-commit(1)",
    ],
};

const HELP: Manual = Manual {
    description: &[
        "gitserious help shows the manual page for COMMAND, or the gitserious(1) overview if no \
         command is given.",
        "In a terminal, help opens the page in the interactive interface. When standard input or \
         output is not a terminal, or GITSERIOUS_NO_TUI is set, it prints the page as text.",
        "The -h and --help options print a shorter summary. Commands do not accept -h or --help, \
         so use gitserious\u{a0}help\u{a0}COMMAND instead.",
    ],
    examples: &[
        ("gitserious help commit", "Show the manual page for commit."),
        (
            "gitserious help commit | less",
            "Print the commit page as text and read it in a pager.",
        ),
    ],
    exit_status: &[
        ("0", "The page was shown or printed."),
        ("1", "gitserious failed. The reason is printed to stderr."),
        (
            "2",
            "COMMAND is not a gitserious command. The valid commands are printed to stderr.",
        ),
    ],
    environment: &[
        (
            "GITSERIOUS_NO_TUI",
            "Set to any value other than empty or 0 to print pages as text instead of opening them \
             in the interface.",
        ),
        (
            "COLUMNS",
            "The width for printed pages when the terminal width is unknown. Pages are never wider \
             than 80 columns.",
        ),
    ],
    files: &[],
    reporting_bugs: &[],
    see_also: &["gitserious(1)"],
};

const INIT: Manual = Manual {
    description: &[
        "gitserious init adds gitserious to the git repository that contains the current \
         directory. It writes gitserious.toml at the root of the repository with complete copies \
         of the taxonomies your Library gives new projects, and makes the Library's default \
         taxonomy the project's default. It also creates .gitserious/, which holds local state and \
         is ignored by git.",
        "Commit gitserious.toml on its own so everyone working on the project uses the same \
         taxonomies.",
        "If gitserious.toml already exists, init leaves it unchanged, recreates .gitserious/ if it \
         is missing, and succeeds.",
        "Init does not create a git repository, and fails outside one. Run git\u{a0}init first.",
        "Init never opens the interactive interface, so it works in scripts. It prints one line \
         naming the repository root and the project's default taxonomy.",
    ],
    examples: &[
        (
            "git init && gitserious init",
            "Create a repository and add gitserious to it.",
        ),
        (
            "gitserious init",
            "Add gitserious to the repository you are in. Running it again is safe, because it \
             never rewrites gitserious.toml.",
        ),
    ],
    exit_status: &[
        (
            "0",
            "gitserious was initialized, or was already initialized.",
        ),
        (
            "1",
            "Init failed. For example, the current directory is not in a git repository, or \
             gitserious.toml or the Library could not be read. The reason is printed to stderr.",
        ),
        (
            "2",
            "The command line was invalid, such as an unexpected argument.",
        ),
    ],
    environment: &[],
    files: &[
        (
            "gitserious.toml",
            "The project's taxonomies, at the root of the repository.",
        ),
        (
            ".gitserious/",
            "Local state for the project, ignored by git.",
        ),
        (
            "$XDG_CONFIG_HOME/gitserious/config.toml",
            "The Library that init copies from (see gitserious-config(1)).",
        ),
    ],
    reporting_bugs: &[],
    see_also: &[
        "gitserious(1)",
        "gitserious-config(1)",
        "gitserious-commit(1)",
        "git-init(1)",
    ],
};
