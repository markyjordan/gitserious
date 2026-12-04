use clap::Subcommand;

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Create a commit with a structured message.
    Commit,
    /// Browse the project's taxonomies and edit your Library.
    Config,
    /// Display documentation for gitserious commands.
    Help {
        /// The command to document
        command: Option<String>,
    },
    /// Initialize gitserious in the current repository.
    Init,
}
