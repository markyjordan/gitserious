use clap::Subcommand;

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Create a commit with a structured message.
    Commit,
    /// Browse the project's taxonomies and edit your Library.
    Config,
    /// Display documentation for gitserious commands.
    ///
    /// In a terminal, help opens the Help page for the command, or the
    /// Overview without one. Redirected, it prints the command's full
    /// documentation. Commands take no `-h` or `--help`, so this is the
    /// only way to read one's documentation.
    Help {
        /// The command to document
        command: Option<String>,
    },
    /// Initialize gitserious in the current repository.
    ///
    /// Init writes `gitserious.toml` at the root of the current Git repository.
    /// It holds complete copies of the taxonomies your Library gives new
    /// projects. The Library's default taxonomy becomes the project default.
    ///
    /// An existing `gitserious.toml` is never rewritten.
    Init,
}
